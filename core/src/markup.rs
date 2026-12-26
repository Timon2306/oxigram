//! Telegram Desktop's typing shortcuts for formatting: `**bold**`,
//! `__italic__`, `~~strike~~`, `||spoiler||`, `` `code` `` and
//! ```` ```pre``` ````, and also `<u>underline</u>` and `[text](address)`;
//! lines after `> ` are a quote, after `>> ` a collapsed one. The markers are removed and become entities, whose
//! offsets count UTF-16 units as Telegram expects.

use grammers_client::tl;

use crate::store::chats::Entity;

/// Markers that wrap a span, longest first so ``` wins over `.
const MARKERS: [(&str, Kind); 6] = [
    ("```", Kind::Pre),
    ("**", Kind::Bold),
    ("__", Kind::Italic),
    ("~~", Kind::Strike),
    ("||", Kind::Spoiler),
    ("`", Kind::Code),
];

/// What each line of a quote, or of a collapsed one, starts with.
pub const QUOTE: &str = "> ";
pub const COLLAPSED_QUOTE: &str = ">> ";

/// The mark of a quote a line starts with, or "".
pub fn quote_mark(line: &str) -> &'static str {
    [QUOTE, COLLAPSED_QUOTE].into_iter().find(|mark| line.starts_with(mark)).unwrap_or_default()
}

/// The quote `text` starts with: its mark, its text with the place of each byte
/// in `text`, and what follows it.
fn split_quote(text: &str) -> Option<(&'static str, String, Vec<usize>, &str)> {
    let mark = Some(quote_mark(text)).filter(|mark| !mark.is_empty())?;
    let lines: Vec<&str> = text
        .split('\n')
        // The space after the mark of an empty last line is trimmed on sending.
        .map_while(|line| line.strip_prefix(mark).or((line == mark.trim_end()).then_some("")))
        .collect();
    let len = lines.iter().map(|line| mark.len() + line.len() + 1).sum::<usize>() - 1;
    let quote = lines.join("\n").trim_end().to_owned();
    let mut from = Vec::with_capacity(len);
    for line in &lines {
        let start = from.last().map_or(0, |at| at + 1) + mark.len();
        // The line and its break.
        from.extend(start..=start + line.len());
    }
    (!quote.is_empty()).then(|| (mark, quote, from, text.get(len..).unwrap_or_default()))
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Kind {
    Bold,
    Italic,
    Strike,
    Spoiler,
    Code,
    Pre,
}

/// Splits `text` into the plain text to send and its formatting.
pub fn parse(text: &str) -> (String, Vec<tl::enums::MessageEntity>) {
    let (plain, entities, _) = parse_part(text, true);
    (plain, entities)
}

/// The same as [`parse`] for the message field, which shows the formatting
/// while it is typed: also where in `text` each byte of the plain text is.
pub fn preview(text: &str) -> (String, Vec<Entity>, Vec<usize>) {
    let (plain, entities, from) = parse_part(text, true);
    (plain, crate::chats::entities(&entities), from)
}

/// The text between `open` and `close` at the start of `text`.
fn between<'a>(text: &'a str, open: &str, close: &str) -> Option<&'a str> {
    let inner = text.strip_prefix(open)?;
    inner.find(close).map(|end| &inner[..end]).filter(|inner| !inner.is_empty())
}

/// `[label](address)` at the start of `text`: the label, the address and the
/// length of it all.
fn link(text: &str) -> Option<(&str, &str, usize)> {
    let label = between(text, "[", "](").filter(|label| !label.contains(['\n', ']']))?;
    let url = between(&text[label.len() + 2..], "(", ")")?;
    let is_url = !url.contains(char::is_whitespace) && (url.contains("://") || url.contains('.'));
    is_url.then_some((label, url, label.len() + url.len() + 4))
}

/// `quotes`: false inside a quote, since Telegram does not nest them.
fn parse_part(text: &str, quotes: bool) -> (String, Vec<tl::enums::MessageEntity>, Vec<usize>) {
    let mut out = String::with_capacity(text.len());
    let mut from: Vec<usize> = Vec::with_capacity(text.len()); // of each byte of `out`
    let mut units: i32 = 0; // UTF-16 length of `out`
    // With their place in `out` and in `text`.
    let mut open: Vec<(Kind, i32, usize)> = Vec::new();
    let mut entities = Vec::new();
    let mut rest = text;

    while !rest.is_empty() {
        let here = text.len() - rest.len();
        // Inside code nothing is parsed until the same marker closes it.
        if let Some(&(kind, start, source)) = open.last() {
            if matches!(kind, Kind::Code | Kind::Pre) {
                let marker = if kind == Kind::Pre { "```" } else { "`" };
                if let Some(end) = rest.find(marker) {
                    let body = &rest[..end];
                    let (language, body) = if kind == Kind::Pre && units == start {
                        split_language(body)
                    } else {
                        ("", body)
                    };
                    out.push_str(body);
                    from.extend(here + end - body.len()..here + end);
                    units += utf16_len(body);
                    open.pop();
                    if units > start {
                        entities.push(entity(kind, start, units - start, language));
                    }
                    rest = &rest[end + marker.len()..];
                    continue;
                }
                // Never closed: the marker was literal after all.
                open.pop();
                let marker_units = utf16_len(marker);
                put_back(&mut out, &mut from, start, marker, source);
                units += marker_units;
                for entity in &mut entities {
                    shift_after(entity, start, marker_units);
                }
                continue;
            }
        }

        let line_start = matches!(text[..here].chars().next_back(), None | Some('\n'));
        if quotes && line_start && let Some((mark, quote, places, after)) = split_quote(rest) {
            let (quote, inner, inner_from) = parse_part(&quote, false);
            let length = utf16_len(&quote);
            let collapsed = mark == COLLAPSED_QUOTE;
            entities.push(tl::types::MessageEntityBlockquote { collapsed, offset: units, length }.into());
            entities.extend(inner.into_iter().map(|mut entity| {
                shift_after(&mut entity, 0, units);
                entity
            }));
            out.push_str(&quote);
            from.extend(inner_from.into_iter().map(|at| here + places[at]));
            units += length;
            rest = after;
            continue;
        }

        // What has different marks at its two ends.
        let pair = match link(rest) {
            Some((label, url, len)) => Some((label, 1, len, Some(url))),
            None => between(rest, "<u>", "</u>").map(|inner| (inner, 3, inner.len() + 7, None)),
        };
        if let Some((inner, skip, len, url)) = pair {
            let (inner, entities_inside, inner_from) = parse_part(inner, false);
            let (offset, length) = (units, utf16_len(&inner));
            entities.push(match url {
                Some(url) => {
                    let scheme = if url.contains("://") { "" } else { "https://" };
                    tl::types::MessageEntityTextUrl { offset, length, url: format!("{scheme}{url}") }.into()
                }
                None => tl::types::MessageEntityUnderline { offset, length }.into(),
            });
            entities.extend(entities_inside.into_iter().map(|mut entity| {
                shift_after(&mut entity, 0, units);
                entity
            }));
            out.push_str(&inner);
            from.extend(inner_from.into_iter().map(|at| here + skip + at));
            units += length;
            rest = &rest[len..];
            continue;
        }

        if let Some(&(marker, kind)) = MARKERS.iter().find(|(m, _)| rest.starts_with(m)) {
            if let Some(index) = open.iter().rposition(|(k, ..)| *k == kind) {
                // Closing. Markers opened inside it and never closed were
                // literal text: put them back where they were typed.
                let inner: Vec<(Kind, i32, usize)> = open.drain(index + 1..).collect();
                let (_, start, _) = open.pop().expect("index is in range");
                for (inner_kind, at, source) in inner.into_iter().rev() {
                    let text = MARKERS.iter().find(|(_, k)| *k == inner_kind).expect("known kind").0;
                    put_back(&mut out, &mut from, at, text, source);
                    units += utf16_len(text);
                    for entity in &mut entities {
                        shift_after(entity, at, utf16_len(text));
                    }
                }
                if units > start {
                    entities.push(entity(kind, start, units - start, ""));
                }
            } else {
                open.push((kind, units, here));
            }
            rest = &rest[marker.len()..];
            continue;
        }

        let c = rest.chars().next().expect("rest is not empty");
        out.push(c);
        from.extend(here..here + c.len_utf8());
        units += c.len_utf16() as i32;
        rest = &rest[c.len_utf8()..];
    }

    // Markers never closed stay as typed: put them back, last first.
    while let Some((kind, start, source)) = open.pop() {
        let marker = MARKERS.iter().find(|(_, k)| *k == kind).expect("known kind").0;
        let marker_units = utf16_len(marker);
        put_back(&mut out, &mut from, start, marker, source);
        for entity in &mut entities {
            shift_after(entity, start, marker_units);
        }
    }
    entities.sort_by_key(offset_of);
    (out, entities, from)
}

/// Inserts a marker that was literal text after all at the UTF-16 offset `at`.
fn put_back(out: &mut String, from: &mut Vec<usize>, at: i32, marker: &str, source: usize) {
    let index = byte_index(out, at);
    out.insert_str(index, marker);
    from.splice(index..index, source..source + marker.len());
}

/// The language on the first line of a block of code, or "", and the code.
fn split_language(body: &str) -> (&str, &str) {
    let is_language = |line: &str| line.chars().all(|c| c.is_ascii_alphanumeric() || "+-#._".contains(c));
    body.split_once('\n').filter(|(first, _)| is_language(first)).unwrap_or(("", body))
}

fn utf16_len(text: &str) -> i32 {
    text.encode_utf16().count() as i32
}

/// The byte index in `text` of the given UTF-16 offset.
fn byte_index(text: &str, units: i32) -> usize {
    let mut count = 0;
    for (index, c) in text.char_indices() {
        if count >= units {
            return index;
        }
        count += c.len_utf16() as i32;
    }
    text.len()
}

fn entity(kind: Kind, offset: i32, length: i32, language: &str) -> tl::enums::MessageEntity {
    use tl::types as t;
    match kind {
        Kind::Bold => t::MessageEntityBold { offset, length }.into(),
        Kind::Italic => t::MessageEntityItalic { offset, length }.into(),
        Kind::Strike => t::MessageEntityStrike { offset, length }.into(),
        Kind::Spoiler => t::MessageEntitySpoiler { offset, length }.into(),
        Kind::Code => t::MessageEntityCode { offset, length }.into(),
        Kind::Pre => t::MessageEntityPre {
            offset,
            length,
            language: language.to_owned(),
        }
        .into(),
    }
}

fn offset_of(entity: &tl::enums::MessageEntity) -> i32 {
    use tl::enums::MessageEntity as E;
    match entity {
        E::Bold(e) => e.offset,
        E::Italic(e) => e.offset,
        E::Strike(e) => e.offset,
        E::Spoiler(e) => e.offset,
        E::Code(e) => e.offset,
        E::Pre(e) => e.offset,
        E::Blockquote(e) => e.offset,
        E::Underline(e) => e.offset,
        E::TextUrl(e) => e.offset,
        _ => 0,
    }
}

/// Moves an entity right when text was inserted at or before its start.
fn shift_after(entity: &mut tl::enums::MessageEntity, at: i32, by: i32) {
    use tl::enums::MessageEntity as E;
    let offset = match entity {
        E::Bold(e) => &mut e.offset,
        E::Italic(e) => &mut e.offset,
        E::Strike(e) => &mut e.offset,
        E::Spoiler(e) => &mut e.offset,
        E::Code(e) => &mut e.offset,
        E::Pre(e) => &mut e.offset,
        E::Blockquote(e) => &mut e.offset,
        E::Underline(e) => &mut e.offset,
        E::TextUrl(e) => &mut e.offset,
        _ => return,
    };
    if *offset >= at {
        *offset += by;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn spans(text: &str) -> (String, Vec<(&'static str, i32, i32)>) {
        use tl::enums::MessageEntity as E;
        let (plain, entities) = parse(text);
        let list = entities
            .iter()
            .map(|entity| match entity {
                E::Bold(e) => ("bold", e.offset, e.length),
                E::Italic(e) => ("italic", e.offset, e.length),
                E::Strike(e) => ("strike", e.offset, e.length),
                E::Spoiler(e) => ("spoiler", e.offset, e.length),
                E::Code(e) => ("code", e.offset, e.length),
                E::Pre(e) => ("pre", e.offset, e.length),
                E::Blockquote(e) => (if e.collapsed { "collapsed" } else { "quote" }, e.offset, e.length),
                E::Underline(e) => ("underline", e.offset, e.length),
                E::TextUrl(e) => ("link", e.offset, e.length),
                _ => ("other", 0, 0),
            })
            .collect();
        (plain, list)
    }

    #[test]
    fn plain_text_is_untouched() {
        assert_eq!(spans("привет, мир"), ("привет, мир".into(), vec![]));
    }

    #[test]
    fn markers_become_entities() {
        assert_eq!(
            spans("a **b** __c__ ~~d~~ ||e|| `f`"),
            (
                "a b c d e f".into(),
                vec![("bold", 2, 1), ("italic", 4, 1), ("strike", 6, 1), ("spoiler", 8, 1), ("code", 10, 1)]
            )
        );
    }

    #[test]
    fn offsets_count_utf16_units() {
        // The emoji is two UTF-16 units.
        assert_eq!(spans("😀 **жир**"), ("😀 жир".into(), vec![("bold", 3, 3)]));
    }

    #[test]
    fn code_keeps_markers_inside() {
        assert_eq!(spans("`**x**`"), ("**x**".into(), vec![("code", 0, 5)]));
        assert_eq!(
            spans("```rust\nfn main() {}\n```"),
            ("fn main() {}\n".into(), vec![("pre", 0, 13)])
        );
    }

    #[test]
    fn code_keeps_its_language() {
        for (body, language, code) in [
            ("c++\nint a;", "c++", "int a;"),
            ("\nfn\na", "", "fn\na"),
            ("}\na", "", "}\na"),
            ("npm install", "", "npm install"),
        ] {
            let (text, entities) = parse(&format!("```{body}```"));
            let [tl::enums::MessageEntity::Pre(pre)] = &entities[..] else { panic!("{entities:?}") };
            assert_eq!((text.as_str(), pre.language.as_str()), (code, language));
        }
    }

    #[test]
    fn quotes_take_whole_lines() {
        assert_eq!(
            spans("hi\n> 😀 **a**\n> \n> b\n>> c\nend"),
            ("hi\n😀 a\n\nb\nc\nend".into(), vec![("quote", 3, 7), ("bold", 6, 1), ("collapsed", 11, 1)])
        );
        assert_eq!(spans(">> a\n>>"), ("a".into(), vec![("collapsed", 0, 1)]));
        // Marks opened before a quote and never closed do not shift it.
        assert_eq!(spans("2 ** 3\n> a ** b"), ("2 ** 3\na ** b".into(), vec![("quote", 7, 6)]));
        // Not at the start of a line, without a space, empty, in code.
        for text in ["a > b", ">_<", ">>> 1", "> "] {
            assert_eq!(spans(text), (text.into(), vec![]));
        }
        assert_eq!(spans("```\n> a```"), ("> a".into(), vec![("pre", 0, 3)]));
    }

    #[test]
    fn underline_and_links() {
        assert_eq!(
            spans("**a** <u>b __c__</u> [d **e**](x.org/f)!"),
            ("a b c d e!".into(), vec![("bold", 0, 1), ("underline", 2, 3), ("italic", 4, 1), ("link", 6, 3), ("bold", 8, 1)])
        );
        let (_, entities, _) = preview("[a](x.org) [b](tg://c)");
        let targets: Vec<_> = entities.iter().filter_map(|e| e.target.as_deref()).collect();
        assert_eq!(targets, ["https://x.org", "tg://c"]);
        for text in ["a[0](b)", "[a](b c.d)", "[](x.org)", "<u></u>", "<u>a", "`<u>a</u>`"] {
            assert!(!spans(text).1.iter().any(|(kind, ..)| matches!(*kind, "link" | "underline")), "{text}");
        }
    }

    /// Every byte of the plain text is the byte of the source it came from.
    #[test]
    fn preview_knows_the_source() {
        for text in [
            "a **б** ||c __d|| `**` ** e",
            "> 😀 **a**\n> \n> [b](x.org) <u>я</u>\n>> `c\n>>",
            "```rust\nfn```\n> ```\n> a\n> ``` __x",
            "**a `b",
        ] {
            let (plain, _, from) = preview(text);
            assert_eq!(plain.as_bytes(), from.iter().map(|&at| text.as_bytes()[at]).collect::<Vec<_>>(), "{text}");
            assert!(from.is_sorted_by(|a, b| a < b), "{text}");
        }
    }

    #[test]
    fn unclosed_markers_stay_literal() {
        assert_eq!(spans("2 ** 3"), ("2 ** 3".into(), vec![]));
        assert_eq!(spans("a `b"), ("a `b".into(), vec![]));
        assert_eq!(spans("**a __b**"), ("a __b".into(), vec![("bold", 0, 5)]));
    }

    #[test]
    fn nesting_works() {
        assert_eq!(
            spans("**жирный __и курсив__**"),
            ("жирный и курсив".into(), vec![("bold", 0, 15), ("italic", 7, 8)])
        );
    }
}
