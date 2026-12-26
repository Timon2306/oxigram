//! Formatting and links in message text: bold, italic, code, quotes…, bare
//! URLs, hidden links (TextUrl), @mentions, mentions by name, #hashtags and
//! e-mail addresses.
//!
//! The bubble draws such a message through Slint's `StyledText`, built from
//! the message's entities. Where a link points is encoded in its target:
//! `oxi-hidden:`, `oxi-mention:`, `oxi-user:`, `oxi-tag:` and `oxi-copy:` (code)
//! are handled here; anything else is a plain URL for the browser.

use i_slint_common::styled_text::{FormattedSpan, Style};
use oxigram_core::actions;
use oxigram_core::tr;
use oxigram_core::store::chats::{Entity, MessageRow};
use slint::StyledText;

use crate::{BlockKind, TextBlock, code, format, run, tg, ui, with_app};

/// A link in a message, for "Копировать ссылку".
pub struct Link {
    /// What is copied: the URL, "@name" or "#tag".
    pub copy: String,
}

pub fn wire(ui: &crate::AppWindow) {
    ui.on_open_link(|target| open(target.as_str()));
    ui.on_open_reply(crate::replies::open);
}

/// The kinds of entities drawn as links.
fn is_link(kind: &str) -> bool {
    matches!(kind, "url" | "textUrl" | "mention" | "mentionName" | "hashtag" | "email")
}

/// The UTF-16 range of an entity as a byte range of `text`.
fn byte_range(text: &str, offset: i32, length: i32) -> Option<(usize, usize)> {
    let (start16, end16) = (offset.max(0) as usize, (offset + length).max(0) as usize);
    let (mut start, mut end) = (None, None);
    let mut pos16 = 0usize;
    for (byte, ch) in text.char_indices() {
        if pos16 == start16 {
            start = Some(byte);
        }
        if pos16 == end16 {
            end = Some(byte);
        }
        pos16 += ch.len_utf16();
    }
    if pos16 == start16 {
        start = Some(text.len());
    }
    if pos16 == end16 {
        end = Some(text.len());
    }
    match (start, end) {
        (Some(s), Some(e)) if s < e => Some((s, e)),
        _ => None,
    }
}

/// Where a link entity leads, as the StyledText target.
fn target(entity: &Entity, shown: &str) -> Option<String> {
    let shown = shown.trim();
    Some(match entity.kind.as_str() {
        "url" => with_scheme(shown),
        "textUrl" => {
            let url = entity.target.as_deref()?.trim();
            // A link whose text is its own address opens without asking.
            if same_address(url, shown) { with_scheme(url) } else { format!("oxi-hidden:{url}") }
        }
        "mention" => format!("oxi-mention:{}", shown.trim_start_matches('@')),
        "mentionName" => format!("oxi-user:{}", entity.target.as_deref()?),
        "hashtag" => format!("oxi-tag:{shown}"),
        "email" => format!("mailto:{shown}"),
        _ => return None,
    })
}

fn with_scheme(url: &str) -> String {
    let lower = url.to_ascii_lowercase();
    if lower.contains("://") || lower.starts_with("mailto:") || lower.starts_with("tg:") {
        url.to_owned()
    } else {
        format!("https://{url}")
    }
}

/// "https://example.com/" and "example.com" are the same address.
fn same_address(a: &str, b: &str) -> bool {
    fn bare(s: &str) -> String {
        let s = s.trim().to_ascii_lowercase();
        let s = s.split_once("://").map_or(s.as_str(), |(_, rest)| rest).to_owned();
        let s = s.strip_prefix("www.").unwrap_or(&s).to_owned();
        s.trim_end_matches('/').to_owned()
    }
    bare(a) == bare(b)
}

/// The links of a message, in order, without overlaps.
fn spans<'a>(text: &str, entities: &'a [Entity]) -> Vec<(usize, usize, String, &'a Entity)> {
    let mut out: Vec<(usize, usize, String, &Entity)> = Vec::new();
    let mut sorted: Vec<&Entity> = entities.iter().filter(|e| is_link(&e.kind)).collect();
    sorted.sort_by_key(|e| e.offset);
    for entity in sorted {
        let Some((start, end)) = byte_range(text, entity.offset, entity.length) else { continue };
        if out.last().is_some_and(|(_, last_end, _, _)| start < *last_end) {
            continue;
        }
        if let Some(target) = target(entity, &text[start..end]) {
            out.push((start, end, target, entity));
        }
    }
    out
}

/// The links to offer in the message menu.
pub fn links(m: &MessageRow) -> Vec<Link> {
    let mut out: Vec<Link> = Vec::new();
    for (start, end, _, entity) in spans(&m.text, &m.entities) {
        let shown = m.text[start..end].trim().to_owned();
        let copy = match entity.kind.as_str() {
            "textUrl" => entity.target.clone().unwrap_or(shown),
            "url" => with_scheme(&shown),
            "mentionName" => continue,
            _ => shown,
        };
        if !out.iter().any(|l| l.copy == copy) {
            out.push(Link { copy });
        }
    }
    out
}

/// "Копировать ссылку" (`link-N` is the N-th link of the menu).
pub fn copy_link(id: i32, action: &str) {
    let Some(index) = action.strip_prefix("link-").and_then(|n| n.parse::<usize>().ok()) else { return };
    let Some(Some(row)) = with_app(|app| app.messages.iter().find(|m| m.id == id).cloned()) else { return };
    let Some(link) = links(&row).into_iter().nth(index) else { return };
    if let Some(ui) = ui() {
        ui.invoke_copy_text(link.copy.into());
    }
    crate::menus::toast(tr!("Link copied"));
}

/// The text as drawn with formatting: whole (to measure it, and for a single
/// line) and cut into blocks at quotes and code. `None` when there is nothing
/// to format (it is then drawn as plain text, which is cheaper). While spoilers
/// are `masked` links are left out: they would lead to the mask. `dark` picks
/// the colors of code (see code.rs).
pub fn rich(text: &str, entities: &[Entity], masked: bool, dark: bool) -> Option<(StyledText, Vec<TextBlock>)> {
    let mut styles = Vec::new();
    let mut links = Vec::new();
    let mut cuts = Vec::new();
    for entity in entities {
        let Some((start, end)) = byte_range(text, entity.offset, entity.length) else { continue };
        let style = match entity.kind.as_str() {
            "bold" => Style::Strong,
            "italic" => Style::Emphasis,
            "underline" => Style::Underline,
            "strike" => Style::Strikethrough,
            kind @ ("code" | "pre") => {
                if kind == "pre" {
                    cuts.push((start, end, BlockKind::Code, false, entity.target.as_deref().unwrap_or_default()));
                }
                // As in Telegram, a click on code copies it.
                if !masked {
                    links.push((start..end, format!("oxi-copy:{}", &text[start..end])));
                }
                Style::Code
            }
            kind @ ("quote" | "collapsedQuote") => {
                cuts.push((start, end, BlockKind::Quote, kind == "collapsedQuote", ""));
                continue;
            }
            _ => continue,
        };
        styles.push(FormattedSpan { range: start..end, style });
    }
    if !masked {
        for (start, end, target, _) in spans(text, entities) {
            styles.push(FormattedSpan { range: start..end, style: Style::Link });
            links.push((start..end, target));
        }
    }
    if styles.is_empty() && cuts.is_empty() {
        return None;
    }

    let mut blocks = Vec::new();
    let mut push = |start: usize, end: usize, kind, collapsed, language: &str| {
        // The line breaks around a block are the gap between blocks.
        let part = &text[start..end];
        let start = start + part.len() - part.trim_start_matches('\n').len();
        let end = start + part.trim_matches('\n').len();
        if start < end {
            let mut block = TextBlock { kind, collapsed, ..Default::default() };
            // A code block has a font and colors of its own instead of styles.
            if kind == BlockKind::Code && !masked {
                let language = if language.is_empty() { code::detect(&text[start..end]) } else { language };
                block.title = if language.is_empty() { tr!("Code") } else { code::title(language).to_owned() }.into();
                block.copy = format!("oxi-copy:{}", &text[start..end]).into();
                block.text = StyledText::from_spans(text, start..end, &code::colors(language, text, start..end, dark), &links);
            } else {
                let styles = if kind == BlockKind::Code { &[][..] } else { &styles[..] };
                block.text = StyledText::from_spans(text, start..end, styles, &links);
            }
            blocks.push(block);
        }
    };
    cuts.sort_by_key(|&(start, end, ..)| (start, std::cmp::Reverse(end)));
    let mut at = 0;
    for (start, end, kind, collapsed, language) in cuts {
        // Code inside a quote stays part of the quote.
        if start >= at {
            push(at, start, BlockKind::Plain, false, "");
            push(start, end, kind, collapsed, language);
            at = end;
        }
    }
    push(at, text.len(), BlockKind::Plain, false, "");
    Some((StyledText::from_spans(text, 0..text.len(), &styles, &links), blocks))
}

/// The room quotes and code take beside their text (see BlockView).
pub fn margin(blocks: &[TextBlock]) -> f32 {
    let margin = |b: &TextBlock| if b.kind == BlockKind::Quote { 34.0 } else if b.kind == BlockKind::Code { 18.0 } else { 0.0 };
    blocks.iter().map(margin).fold(0.0, f32::max)
}

/// Asks before opening an address the user has not seen (hidden links,
/// inline buttons, bot answers).
pub fn confirm_url(url: &str) {
    open(&format!("oxi-hidden:{url}"));
}

/// A click on a link.
fn open(target: &str) {
    if let Some(url) = target.strip_prefix("oxi-hidden:") {
        let shown = url.to_owned();
        let url = url.to_owned();
        crate::menus::confirm(&tr!("Open the link?"), &shown, &tr!("Open"), "", move |_| open_url(&url));
    } else if let Some(name) = target.strip_prefix("oxi-mention:") {
        open_username(name.to_owned(), None);
    } else if let Some(id) = target.strip_prefix("oxi-user:") {
        if let Ok(id) = id.parse::<i64>() {
            crate::open_chat(id);
        }
    } else if let Some(rest) = target.strip_prefix("oxi-poll:") {
        if let Some((peer, msg_id)) = rest.split_once(':')
            && let (Ok(peer), Ok(msg_id)) = (peer.parse::<i64>(), msg_id.parse::<i32>())
        {
            crate::polls::open(peer, msg_id);
        }
    } else if let Some(code) = target.strip_prefix("oxi-copy:") {
        if let Some(ui) = ui() {
            ui.invoke_copy_text(code.into());
        }
        crate::menus::toast(tr!("Text copied"));
    } else if let Some(tag) = target.strip_prefix("oxi-tag:") {
        // As in Telegram Desktop: the hashtag is searched in this chat.
        if let Some(ui) = ui() {
            ui.invoke_search_in_chat(tag.into());
        }
    } else {
        open_url(target);
    }
}

/// t.me/name and tg://resolve?domain=name open the chat in Oxigram; other
/// addresses go to the browser.
pub fn open_url(url: &str) {
    if let Some(name) = telegram_username(url) {
        open_username(name, Some(url.to_owned()));
        return;
    }
    browse(url);
}

/// The @username a Telegram link points to.
fn telegram_username(url: &str) -> Option<String> {
    let lower = url.to_ascii_lowercase();
    let rest = lower.split_once("://").map_or(lower.as_str(), |(_, r)| r);
    if let Some(query) = rest.strip_prefix("resolve?") {
        return query.split('&').find_map(|p| p.strip_prefix("domain=")).map(str::to_owned);
    }
    let rest = rest.strip_prefix("www.").unwrap_or(rest);
    let path = rest.strip_prefix("t.me/").or_else(|| rest.strip_prefix("telegram.me/"))?;
    let name = path.split(['/', '?', '#']).next()?;
    // Invites (+…, joinchat) and service paths are not usernames.
    let valid = name.len() >= 4
        && name.chars().all(|c| c.is_ascii_alphanumeric() || c == '_')
        && !matches!(name, "joinchat" | "addstickers" | "addemoji" | "share" | "proxy" | "socks" | "setlanguage");
    // A link to a post (t.me/name/123) still opens the chat.
    valid.then(|| name.to_owned())
}

/// Opens the chat of @name, or the link (or t.me/name) in the browser when
/// the name does not resolve.
fn open_username(name: String, fallback: Option<String>) {
    let query = name.clone();
    run(async move { actions::resolve_username(tg(), &query).await }, move |result| match result {
        Ok(chat) => {
            with_app(|app| crate::search::remember_stranger(app, &chat));
            crate::open_chat(chat.id);
        }
        Err(err) if err.code == "USERNAME_NOT_OCCUPIED" || err.code == "USERNAME_INVALID" => {
            browse(&fallback.unwrap_or_else(|| format!("https://t.me/{name}")));
        }
        Err(err) => crate::menus::toast(&format::error(&err)),
    });
}

/// The system's browser.
fn browse(url: &str) {
    let lower = url.to_ascii_lowercase();
    // Only web and mail addresses: never a local file or program.
    if !(lower.starts_with("http://") || lower.starts_with("https://") || lower.starts_with("mailto:")) {
        crate::menus::toast(tr!("This link cannot be opened"));
        return;
    }
    #[cfg(windows)]
    let result: Result<(), ()> = {
        use std::os::windows::ffi::OsStrExt;
        use windows::Win32::UI::Shell::ShellExecuteW;
        use windows::Win32::UI::WindowsAndMessaging::SW_SHOWNORMAL;
        use windows::core::{PCWSTR, w};
        let wide: Vec<u16> = std::ffi::OsStr::new(url).encode_wide().chain(Some(0)).collect();
        let code = unsafe { ShellExecuteW(None, w!("open"), PCWSTR(wide.as_ptr()), None, None, SW_SHOWNORMAL) };
        if code.0 as usize > 32 { Ok(()) } else { Err(()) }
    };
    #[cfg(target_os = "macos")]
    let result = std::process::Command::new("open").arg(url).spawn().map(drop).map_err(drop);
    #[cfg(all(unix, not(target_os = "macos")))]
    let result = std::process::Command::new("xdg-open").arg(url).spawn().map(drop).map_err(drop);
    if result.is_err() {
        crate::menus::toast(tr!("Could not open the browser"));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn entity(kind: &str, offset: i32, length: i32, target: Option<&str>) -> Entity {
        Entity { kind: kind.into(), offset, length, target: target.map(Into::into) }
    }

    /// The whole text, formatted, as Slint's markdown would make it.
    fn assert_rich(text: &str, entities: &[Entity], markdown: &str) {
        let (whole, blocks) = rich(text, entities, false, true).unwrap();
        assert_eq!(whole, StyledText::from_markdown(markdown).unwrap());
        assert_eq!(blocks, [TextBlock { text: whole, ..Default::default() }]);
    }

    #[test]
    fn plain_text_is_not_rich() {
        assert!(rich("hello *world*", &[], false, true).is_none());
        assert!(rich("+49 123", &[entity("phone", 0, 7, None)], false, true).is_none());
    }

    #[test]
    fn styles_and_utf16_offsets() {
        // "😀 " is 3 UTF-16 units.
        assert_rich("😀 bold *x*", &[entity("bold", 3, 4, None)], "😀 **bold** \\*x\\*");
        let styles = [entity("italic", 0, 1, None), entity("strike", 2, 1, None), entity("underline", 4, 1, None)];
        assert_rich("a b c", &styles, "*a* ~~b~~ <u>c</u>");
        // A style over a line break goes on in the next line.
        assert_rich("ab\ncd", &[entity("bold", 1, 3, None)], "a**b**\n**c**d");
    }

    #[test]
    fn links_keep_their_targets() {
        assert_rich("see example.com", &[entity("url", 4, 11, None)], "see [example.com](<https://example.com>)");
        assert_rich("@name!", &[entity("mention", 0, 5, None)], "[@name](<oxi-mention:name>)!");
        assert_rich("click here", &[entity("textUrl", 6, 4, Some("https://x.org/a"))], "click [here](<oxi-hidden:https://x.org/a>)");
        // Text equal to the address opens directly.
        assert_rich("x.org/a", &[entity("textUrl", 0, 7, Some("https://x.org/a"))], "[x.org/a](<https://x.org/a>)");
        // Behind a mask only the formatting stays.
        assert!(rich("▰▰▰▰▰", &[entity("mention", 0, 5, None)], true, true).is_none());
    }

    /// Code that copies itself on a click.
    fn copied(text: &str, styles: &[FormattedSpan]) -> StyledText {
        StyledText::from_spans(text, 0..text.len(), styles, &[(0..text.len(), format!("oxi-copy:{text}"))])
    }

    #[test]
    fn code_is_copied_but_not_from_under_a_mask() {
        let entities = [entity("code", 0, 1, None)];
        let styles = [FormattedSpan { range: 0..1, style: Style::Code }];
        assert_eq!(rich("c", &entities, false, true).unwrap().0, copied("c", &styles));
        assert_eq!(rich("c", &entities, true, true).unwrap().0, StyledText::from_markdown("`c`").unwrap());
    }

    #[test]
    fn quotes_and_code_are_blocks() {
        let text = "hi\nquote\nlet a;\n\nend";
        let entities = [entity("pre", 9, 6, Some("js")), entity("collapsedQuote", 3, 5, None), entity("bold", 3, 5, None)];
        let (_, blocks) = rich(text, &entities, false, true).unwrap();
        let keyword = code::colors("js", "let a;", 0..6, true);
        assert_eq!(keyword.len(), 1);
        let block = |markdown: &str, kind| TextBlock {
            text: if kind == BlockKind::Code { copied(markdown, &keyword) } else { StyledText::from_markdown(markdown).unwrap() },
            kind,
            collapsed: kind == BlockKind::Quote,
            title: if kind == BlockKind::Code { "JavaScript" } else { "" }.into(),
            copy: if kind == BlockKind::Code { "oxi-copy:let a;" } else { "" }.into(),
            open: false,
        };
        assert_eq!(
            blocks,
            [
                block("hi", BlockKind::Plain),
                block("**quote**", BlockKind::Quote),
                block("let a;", BlockKind::Code),
                block("end", BlockKind::Plain),
            ]
        );
    }

    #[test]
    fn telegram_links() {
        assert_eq!(telegram_username("https://t.me/durov").as_deref(), Some("durov"));
        assert_eq!(telegram_username("t.me/durov/123").as_deref(), Some("durov"));
        assert_eq!(telegram_username("tg://resolve?domain=durov").as_deref(), Some("durov"));
        assert_eq!(telegram_username("https://t.me/+AbCdEf"), None);
        assert_eq!(telegram_username("https://t.me/joinchat/abc"), None);
        assert_eq!(telegram_username("https://example.com/durov"), None);
    }
}
