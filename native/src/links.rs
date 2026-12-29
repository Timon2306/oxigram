//! Links and text formatting in message text: bare URLs, hidden links
//! (TextUrl), @mentions, mentions by name, #hashtags, e-mail addresses, bold,
//! italic, underline, strikethrough, inline code, code blocks, and quotes.
//!
//! The bubble draws formatted messages through Slint's built-in `StyledText`
//! from markdown — no extra vendored Slint patches needed. Everything that is
//! not a link or code span is escaped so literal characters never turn into
//! markup. Targets prefixed with `oxi-hidden:`, `oxi-mention:`, `oxi-user:`,
//! `oxi-poll:`, `oxi-tag:`, and `oxi-command:` are handled here; everything else opens in the
//! browser.

use oxigram_core::actions;
use oxigram_core::tr;
use oxigram_core::store::chats::{Entity, MessageRow};

use crate::{format, run, tg, ui, with_app};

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
    matches!(kind, "url" | "textUrl" | "mention" | "mentionName" | "hashtag" | "email" | "command")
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
        "command" => format!("oxi-command:{shown}"),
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

const F_BOLD: u8 = 1;
const F_ITALIC: u8 = 2;
const F_UNDERLINE: u8 = 4;
const F_STRIKE: u8 = 8;
const F_CODE: u8 = 16;
const F_QUOTE: u8 = 32;

/// Emits `text` as Slint `StyledText` markdown with formatting and links, or
/// `None` when the message has no formatting/links (drawn as plain `Text`).
pub fn markdown(text: &str, entities: &[Entity]) -> Option<String> {
    markdown_for_message(text, entities, None, true)
}

/// Checks whether a quote entity should fold after 3 lines (or is explicitly `collapsedQuote`).
fn is_collapsible_quote(slice: &str, kind: &str) -> bool {
    kind == "collapsedQuote" || slice.lines().count() > 3 || slice.chars().count() > 220
}

/// Like `markdown`, additionally folding long or `collapsedQuote` entities to
/// 3 lines with a clickable `Show more` / `Show less` link (`oxi-quote:<msg_id>`).
pub fn markdown_for_message(
    text: &str,
    entities: &[Entity],
    msg_id: Option<i32>,
    expanded: bool,
) -> Option<String> {
    let link_spans = spans(text, entities);
    let mut style_spans: Vec<(usize, usize, u8)> = Vec::new();
    let mut collapsed_cuts: Vec<(usize, usize, usize)> = Vec::new();
    // (start_byte, end_byte, offset, length) for click-to-copy inline `code` spans.
    let mut code_copy_spans: Vec<(usize, usize, i32, i32)> = Vec::new();
    let mut has_toggle = false;
    for entity in entities {
        let flag = match entity.kind.as_str() {
            "bold" => F_BOLD,
            "italic" => F_ITALIC,
            "underline" => F_UNDERLINE,
            "strike" => F_STRIKE,
            "code" | "pre" => F_CODE,
            "quote" | "collapsedQuote" => F_QUOTE,
            _ => continue,
        };
        if let Some((start, end)) = byte_range(text, entity.offset, entity.length) {
            if entity.kind == "code" && msg_id.is_some() {
                code_copy_spans.push((start, end, entity.offset, entity.length));
            }
            if flag == F_QUOTE && msg_id.is_some() && is_collapsible_quote(&text[start..end], &entity.kind) {
                has_toggle = true;
                if !expanded {
                    let preview_end = quote_preview_end(&text[start..end]) + start;
                    if preview_end < end {
                        collapsed_cuts.push((preview_end, end, start));
                    }
                }
            }
            style_spans.push((start, end, flag));
        }
    }
    if link_spans.is_empty() && style_spans.is_empty() {
        return None;
    }

    // Collect every byte boundary where formatting, links, quotes, cuts, or lines change.
    let mut cuts = Vec::with_capacity(2 + (link_spans.len() + style_spans.len() + collapsed_cuts.len()) * 2);
    cuts.push(0);
    cuts.push(text.len());
    for &(s, e, _) in &style_spans {
        cuts.push(s);
        cuts.push(e);
    }
    for &(s, e, _, _) in &link_spans {
        cuts.push(s);
        cuts.push(e);
    }
    for &(s, e, _) in &collapsed_cuts {
        cuts.push(s);
        cuts.push(e);
    }
    for (i, b) in text.bytes().enumerate() {
        if b == b'\n' {
            cuts.push(i);
            cuts.push(i + 1);
        }
    }
    cuts.sort_unstable();
    cuts.dedup();

    let mut out = String::with_capacity(text.len() * 2);
    let mut line_start = true;
    for pair in cuts.windows(2) {
        let (a, b) = (pair[0], pair[1]);
        if a >= b {
            continue;
        }
        if let Some(&(_, end, _)) = collapsed_cuts.iter().find(|&&(cs, ce, _)| cs <= a && b <= ce) {
            if b == end {
                out.push('…');
                if let Some(id) = msg_id {
                    out.push_str(&format!(" [▾ {}](<oxi-quote:{id}>)", tr!("Show more")));
                }
                line_start = false;
            }
            continue;
        }
        let seg = &text[a..b];
        if seg == "\n" {
            if line_start {
                out.push('\u{200B}');
            }
            out.push('\n');
            line_start = true;
            continue;
        }
        let mut flags = 0u8;
        for &(s, e, f) in &style_spans {
            if s <= a && b <= e {
                flags |= f;
            }
        }
        let link = link_spans
            .iter()
            .find(|(s, e, _, _)| *s <= a && b <= *e)
            .map(|(_, _, tgt, _)| tgt.as_str());

        if line_start && (flags & F_QUOTE) != 0 {
            out.push_str("▎\u{00A0}");
            line_start = false;
        }

        if (flags & F_CODE) != 0 {
            let clean = seg.trim_end_matches('\r');
            if !clean.is_empty() {
                if let Some(tgt) = link {
                    out.push('[');
                    push_code(&mut out, clean);
                    out.push_str("](<");
                    out.push_str(&escape_target(tgt));
                    out.push_str(">)");
                } else if let Some(id) = msg_id
                    && let Some(&(_, _, offset, length)) = code_copy_spans.iter().find(|&&(cs, ce, _, _)| cs <= a && b <= ce)
                {
                    out.push('[');
                    push_code(&mut out, clean);
                    out.push_str(&format!("](<oxi-copy:{id}:{offset}:{length}>)"));
                } else {
                    push_code(&mut out, clean);
                }
                line_start = false;
            }
            continue;
        }

        let clean = seg.replace('\r', "");
        if clean.is_empty() {
            continue;
        }
        if link.is_some() {
            out.push('[');
        }
        if (flags & F_BOLD) != 0 {
            out.push_str("**");
        }
        if (flags & F_ITALIC) != 0 {
            out.push('*');
        }
        if (flags & F_UNDERLINE) != 0 {
            out.push_str("<u>");
        }
        if (flags & F_STRIKE) != 0 {
            out.push_str("~~");
        }
        escape_into(&mut out, &clean, line_start);
        if (flags & F_STRIKE) != 0 {
            out.push_str("~~");
        }
        if (flags & F_UNDERLINE) != 0 {
            out.push_str("</u>");
        }
        if (flags & F_ITALIC) != 0 {
            out.push('*');
        }
        if (flags & F_BOLD) != 0 {
            out.push_str("**");
        }
        if let Some(tgt) = link {
            out.push_str("](<");
            out.push_str(&escape_target(tgt));
            out.push_str(">)");
        }
        line_start = false;
    }
    if has_toggle && expanded && let Some(id) = msg_id {
        out.push_str(&format!("\n[▴ {}](<oxi-quote:{id}>)", tr!("Show less")));
    }
    Some(out)
}

/// Splits a message that contains `pre` code blocks into alternating text
/// chunks and Telegram Desktop–style code block cards. Returns an empty Vec
/// when there are no `pre` entities (so plain messages pay zero overhead).
pub fn split_blocks(
    text: &str,
    entities: &[Entity],
    msg_id: i32,
    expanded: bool,
    outgoing: bool,
    light: bool,
) -> slint::ModelRc<crate::MsgBlock> {
    let mut pres: Vec<(usize, usize, &Entity)> = entities
        .iter()
        .filter(|e| e.kind == "pre")
        .filter_map(|e| byte_range(text, e.offset, e.length).map(|(s, end)| (s, end, e)))
        .collect();
    if pres.is_empty() {
        return slint::ModelRc::default();
    }
    pres.sort_by_key(|(s, _, _)| *s);

    let push_text = |out: &mut Vec<crate::MsgBlock>, byte_start: usize, byte_end: usize| {
        let slice = text[byte_start..byte_end].trim_matches('\n');
        if slice.is_empty() {
            return;
        }
        let trim_lead = text[byte_start..byte_end]
            .find(slice)
            .unwrap_or(0);
        let chunk_start = byte_start + trim_lead;
        let chunk_u16 = text[..chunk_start].encode_utf16().count() as i32;
        let slice_u16 = slice.encode_utf16().count() as i32;
        let sub_entities: Vec<Entity> = entities
            .iter()
            .filter(|e| e.kind != "pre")
            .filter_map(|e| {
                let s = e.offset - chunk_u16;
                let end = s + e.length;
                if end <= 0 || s >= slice_u16 {
                    return None;
                }
                let cs = s.max(0);
                let ce = end.min(slice_u16);
                (cs < ce).then(|| Entity {
                    kind: e.kind.clone(),
                    offset: cs,
                    length: ce - cs,
                    target: e.target.clone(),
                })
            })
            .collect();
        let rich = markdown_for_message(slice, &sub_entities, Some(msg_id), expanded)
            .and_then(|md| slint::StyledText::from_markdown(&md).ok());
        out.push(crate::MsgBlock {
            is_code: false,
            plain: slice.into(),
            linked: rich.is_some(),
            rich: rich.unwrap_or_default(),
            ..Default::default()
        });
    };

    let mut out = Vec::new();
    let mut cursor = 0usize;
    for (s, end, entity) in pres {
        if s < cursor {
            continue;
        }
        if s > cursor {
            push_text(&mut out, cursor, s);
        }
        let lang = entity.target.as_deref().map(str::trim).unwrap_or("");
        let code = text[s..end].trim_end_matches('\n');
        let code_lines = crate::syntax::highlight_block(lang, code, outgoing, light);
        out.push(crate::MsgBlock {
            is_code: true,
            lang: lang.into(),
            code: code.into(),
            code_lines,
            offset: entity.offset,
            length: entity.length,
            ..Default::default()
        });
        cursor = end;
    }
    if cursor < text.len() {
        push_text(&mut out, cursor, text.len());
    }
    slint::ModelRc::new(slint::VecModel::from(out))
}

/// Byte offset inside `slice` after at most 3 lines or 180 chars (on a char boundary).
fn quote_preview_end(slice: &str) -> usize {
    let mut lines = 0usize;
    let mut chars = 0usize;
    for (i, ch) in slice.char_indices() {
        if ch == '\n' {
            lines += 1;
            if lines >= 3 {
                return i;
            }
        }
        chars += 1;
        if chars >= 180 {
            return i + ch.len_utf8();
        }
    }
    slice.len()
}

/// Wraps `seg` in enough backticks so embedded backticks stay literal.
fn push_code(out: &mut String, seg: &str) {
    let mut max_run = 0usize;
    let mut cur = 0usize;
    for ch in seg.chars() {
        if ch == '`' {
            cur += 1;
            max_run = max_run.max(cur);
        } else {
            cur = 0;
        }
    }
    let fence = "`".repeat(max_run + 1);
    let pad = seg.starts_with('`') || seg.ends_with('`');
    out.push_str(&fence);
    if pad {
        out.push(' ');
    }
    out.push_str(seg);
    if pad {
        out.push(' ');
    }
    out.push_str(&fence);
}

/// Markdown-safe text: every ASCII punctuation character escaped, leading
/// spaces kept (as no-break spaces), empty lines kept (as a zero-width space,
/// since a blank line would only end the paragraph).
fn escape_into(out: &mut String, text: &str, mut line_start: bool) {
    for ch in text.chars() {
        match ch {
            '\r' => {}
            '\n' => {
                if line_start {
                    out.push('\u{200B}');
                }
                out.push('\n');
                line_start = true;
                continue;
            }
            ' ' | '\t' if line_start => {
                // Still at the start of the line: the next space too.
                out.push('\u{00A0}');
                continue;
            }
            c if c.is_ascii_punctuation() => {
                out.push('\\');
                out.push(c);
            }
            c => out.push(c),
        }
        line_start = false;
    }
}

/// A link target inside `<…>`: no line breaks or angle brackets.
fn escape_target(target: &str) -> String {
    let mut out = String::with_capacity(target.len());
    for ch in target.chars() {
        match ch {
            '<' => out.push_str("%3C"),
            '>' => out.push_str("%3E"),
            '\\' => out.push_str("%5C"),
            '\n' | '\r' => {}
            c => out.push(c),
        }
    }
    out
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
    } else if let Some(id) = target.strip_prefix("oxi-quote:") {
        if let Ok(id) = id.parse::<i32>() {
            with_app(|app| {
                if !app.expanded_quotes.remove(&id) {
                    app.expanded_quotes.insert(id);
                }
                if let Some(index) = app.messages.iter().position(|m| m.id == id) {
                    app.refresh_row(index);
                }
            });
        }
    } else if let Some(rest) = target.strip_prefix("oxi-copy:") {
        let mut parts = rest.split(':');
        if let (Some(id), Some(offset), Some(length)) = (parts.next(), parts.next(), parts.next())
            && let (Ok(id), Ok(offset), Ok(length)) = (id.parse::<i32>(), offset.parse::<i32>(), length.parse::<i32>())
            && let Some(Some(result)) = with_app(|app| {
                let row = app.messages.iter().find(|m| m.id == id)?;
                if row.noforwards {
                    return Some(Err(()));
                }
                let (s, e) = byte_range(&row.text, offset, length)?;
                Some(Ok(row.text[s..e].to_owned()))
            })
        {
            match result {
                Ok(code) => {
                    if let Some(ui) = ui() {
                        ui.invoke_copy_text(code.into());
                    }
                    crate::menus::toast(tr!("Code copied"));
                }
                Err(()) => crate::menus::toast(tr!("Copying is forbidden in this chat")),
            }
        }
    } else if let Some(rest) = target.strip_prefix("oxi-poll:") {
        if let Some((peer, msg_id)) = rest.split_once(':')
            && let (Ok(peer), Ok(msg_id)) = (peer.parse::<i64>(), msg_id.parse::<i32>())
        {
            crate::polls::open(peer, msg_id);
        }
    } else if let Some(tag) = target.strip_prefix("oxi-tag:") {
        // As in Telegram Desktop: the hashtag is searched in this chat.
        if let Some(ui) = ui() {
            ui.invoke_search_in_chat(tag.into());
        }
    } else if let Some(command) = target.strip_prefix("oxi-command:") {
        // Clicking a /command inside a message sends it right away when posting is allowed.
        if command.starts_with('/')
            && ui().is_some_and(|u| u.get_chat_open() && u.get_chat_can_post())
        {
            crate::messages::send_text(command.into());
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

    #[test]
    fn plain_text_has_no_markdown() {
        assert_eq!(markdown("hello *world*", &[]), None);
        assert_eq!(markdown("+49 123", &[entity("phone", 0, 7, None)]), None);
    }

    #[test]
    fn styles_and_quotes_parse_in_slint() {
        let text = "hi bold italic under strike code\nquoted";
        let entities = [
            entity("bold", 3, 4, None),
            entity("italic", 8, 6, None),
            entity("underline", 15, 5, None),
            entity("strike", 21, 6, None),
            entity("code", 28, 4, None),
            entity("quote", 33, 6, None),
        ];
        let md = markdown(text, &entities).unwrap();
        assert!(md.contains("**bold**"), "{md}");
        assert!(md.contains("*italic*"), "{md}");
        assert!(md.contains("<u>under</u>"), "{md}");
        assert!(md.contains("~~strike~~"), "{md}");
        assert!(md.contains("`code`"), "{md}");
        assert!(md.contains("▎\u{00A0}quoted"), "{md}");
        let parsed = slint::StyledText::from_markdown(&md);
        assert!(parsed.is_ok(), "{md:?} -> {parsed:?}");
    }

    #[test]
    fn code_with_backticks_and_overlapping_styles() {
        let md = markdown("a`b", &[entity("code", 0, 3, None)]).unwrap();
        assert_eq!(md, "``a`b``");
        assert!(slint::StyledText::from_markdown(&md).is_ok());

        let md = markdown("hello world", &[entity("bold", 0, 8, None), entity("italic", 4, 7, None)]).unwrap();
        assert!(slint::StyledText::from_markdown(&md).is_ok(), "{md}");
    }

    #[test]
    fn collapsible_quotes_fold_and_expand() {
        let quote = "line 1\nline 2\nline 3\nline 4\nline 5";
        let entities = [entity("collapsedQuote", 0, quote.len() as i32, None)];
        let folded = markdown_for_message(quote, &entities, Some(7), false).unwrap();
        assert!(!folded.contains("line 5"), "{folded}");
        assert!(folded.contains("oxi-quote:7"), "{folded}");
        assert!(slint::StyledText::from_markdown(&folded).is_ok(), "{folded}");

        let expanded = markdown_for_message(quote, &entities, Some(7), true).unwrap();
        assert!(expanded.contains("line 5"), "{expanded}");
        assert!(expanded.contains("oxi-quote:7"), "{expanded}");
        assert!(slint::StyledText::from_markdown(&expanded).is_ok(), "{expanded}");
    }

    #[test]
    fn links_and_escaping() {
        let text = "see example.com, *now*";
        let md = markdown(text, &[entity("url", 4, 11, None)]).unwrap();
        assert_eq!(md, "see [example\\.com](<https://example.com>)\\, \\*now\\*");
    }

    #[test]
    fn hidden_link_asks() {
        let md = markdown("click here", &[entity("textUrl", 6, 4, Some("https://x.org/a"))]).unwrap();
        assert!(md.ends_with("[here](<oxi-hidden:https://x.org/a>)"));
        // Text equal to the address opens directly.
        let md = markdown("x.org/a", &[entity("textUrl", 0, 7, Some("https://x.org/a"))]).unwrap();
        assert!(md.contains("(<https://x.org/a>)"));
    }

    #[test]
    fn utf16_offsets() {
        // "😀 " is 3 UTF-16 units.
        let md = markdown("😀 @name!", &[entity("mention", 3, 5, None)]).unwrap();
        assert_eq!(md, "😀 [\\@name](<oxi-mention:name>)\\!");
    }

    #[test]
    fn lines_survive() {
        let md = markdown("a\n\n  b #tag", &[entity("hashtag", 7, 4, None)]).unwrap();
        assert_eq!(md, "a\n\u{200B}\n\u{00A0}\u{00A0}b [\\#tag](<oxi-tag:#tag>)");
        let parsed = slint::StyledText::from_markdown(&md);
        assert!(parsed.is_ok(), "{parsed:?}");
    }

    #[test]
    fn markdown_parses_for_awkward_text() {
        for text in ["1. list", "# head", "> quote", "    code", "<b>html</b>", "a\n===", "`x`", "[a](b)", "- item"] {
            let full = format!("{text} t.me/x");
            let offset = full.encode_utf16().count() as i32 - 6;
            let md = markdown(&full, &[entity("url", offset, 6, None)]).unwrap();
            assert!(slint::StyledText::from_markdown(&md).is_ok(), "{text:?} -> {md:?}");
        }
    }

    #[test]
    fn bot_command_link() {
        let md = markdown("Try /start now", &[entity("command", 4, 6, None)]).unwrap();
        assert_eq!(md, "Try [\\/start](<oxi-command:/start>) now");
        assert!(slint::StyledText::from_markdown(&md).is_ok());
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
