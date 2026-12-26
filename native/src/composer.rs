//! Formatting in the message field. Its text keeps the marks of markup.rs; the
//! field shows what they do: styles as they are typed, the marks dimmed, and
//! quotes as blocks without marks, which the cursor steps over.

use std::cell::Cell;
use std::ops::Range;

use i_slint_common::styled_text::{FormattedSpan, Style};
use oxigram_core::markup::{self, COLLAPSED_QUOTE, QUOTE, quote_mark};
use oxigram_core::tr;
use slint::{ModelRc, StyledText, VecModel};

use crate::{AppWindow, ComposerQuote, menus, ui};

/// Text of this color takes no room (see `StyledText::style_typed`).
const HIDDEN: Style = Style::Color(0);
/// Half-transparent gray, to be seen in both looks.
const DIM: Style = Style::Color(0xa0808a94);
/// A folded quote shows this many lines, as in a message.
const FOLDED_LINES: usize = 3;

thread_local! {
    /// Where the cursor was, to know which way it goes.
    static CURSOR: Cell<usize> = const { Cell::new(0) };
    /// The app itself moves the cursor: it may stand anywhere meanwhile.
    static EDITING: Cell<bool> = const { Cell::new(false) };
}

pub fn wire(window: &AppWindow) {
    StyledText::style_typed(styles);
    window.on_composer_key(|key, control, shift, anchor, cursor| {
        let range = (anchor.min(cursor).max(0) as usize, anchor.max(cursor).max(0) as usize);
        let action = if control { shortcut(&key, shift) } else { key_action(&key, shift) };
        action.is_some_and(|action| run(action, range.0, range.1))
    });
    window.on_composer_cursor(|cursor| {
        let cursor = cursor.max(0) as usize;
        if EDITING.get() {
            return cursor as i32;
        }
        let Some(ui) = ui() else { return cursor as i32 };
        let to = step_over(&ui.get_composer_text(), cursor, CURSOR.get());
        CURSOR.set(to);
        to as i32
    });
    window.on_fold_quote(|at| {
        let Some(ui) = ui() else { return };
        let text = ui.get_composer_text();
        let at = at.max(0) as usize;
        let mark = if quote_mark(text.get(at..).unwrap_or_default()) == QUOTE { COLLAPSED_QUOTE } else { QUOTE };
        let (new, end) = set_quote(&text, at, at, mark);
        let cursor = step_over(&new, end, new.len());
        apply(&ui, &text, &new, cursor, cursor);
    });
}

/// The quotes under the text, for the window to draw.
pub fn show_quotes(ui: &AppWindow, text: &str) {
    let quotes = quotes(text).into_iter().map(|quote| ComposerQuote {
        at: quote.range.start as i32,
        before: text[..quote.range.start.saturating_sub(1)].into(),
        text: text[quote.range.clone()].into(),
        collapsed: quote.collapsed,
    });
    ui.set_composer_quotes(ModelRc::new(VecModel::from(quotes.collect::<Vec<_>>())));
}

struct Quote {
    range: Range<usize>,
    collapsed: bool,
    /// What a folded one hides, from the end of its last visible line.
    folded: Option<Range<usize>>,
}

/// Runs of lines with the same mark, except in code.
fn quotes(text: &str) -> Vec<Quote> {
    if !text.contains(QUOTE) {
        return Vec::new();
    }
    let (_, _, from) = markup::preview(text);
    let mut quotes: Vec<(Quote, usize)> = Vec::new();
    let mut at = 0;
    for line in text.split('\n') {
        let (start, end) = (at, at + line.len());
        at = end + 1;
        let mark = quote_mark(line);
        // The mark of an empty quote is still plain text.
        if mark.is_empty() || line != mark && from.binary_search(&start).is_ok() {
            continue;
        }
        let collapsed = mark == COLLAPSED_QUOTE;
        match quotes.last_mut().filter(|(q, _)| q.range.end + 1 == start && q.collapsed == collapsed) {
            Some((quote, lines)) => {
                if collapsed && *lines >= FOLDED_LINES {
                    let hidden = quote.folded.as_ref().map_or(quote.range.end, |hidden| hidden.start);
                    quote.folded = Some(hidden..end);
                }
                quote.range.end = end;
                *lines += 1;
            }
            None => quotes.push((Quote { range: start..end, collapsed, folded: None }, 1)),
        }
    }
    quotes.into_iter().map(|(quote, _)| quote).collect()
}

/// How the field draws its text.
fn styles(text: &str) -> Vec<FormattedSpan> {
    let mut spans = Vec::new();
    let mut add = |range: Range<usize>, style| spans.push(FormattedSpan { range, style });
    let (plain, entities, from) = markup::preview(text);
    if entities.is_empty() && !text.contains(QUOTE) {
        return spans;
    }
    for entity in &entities {
        let Some((start, end)) = oxigram_core::store::chats::entity_byte_range(&plain, entity.offset, entity.length) else {
            continue;
        };
        let range = from[start]..from[end - 1] + 1;
        match entity.kind.as_str() {
            "bold" => add(range, Style::Strong),
            "italic" => add(range, Style::Emphasis),
            "strike" => add(range, Style::Strikethrough),
            "underline" => add(range, Style::Underline),
            "code" | "pre" => add(range, Style::Code),
            "textUrl" => {
                add(range.clone(), Style::Underline);
                add(range, Style::Color(0xff5ea5e8));
            }
            _ => {}
        }
    }
    // What did not get into the plain text is marks.
    let mut next = 0;
    for at in from.iter().copied().chain([text.len()]) {
        if at > next {
            add(next..at, DIM);
        }
        next = at + 1;
    }
    for quote in quotes(text) {
        let mut at = quote.range.start;
        for line in text[quote.range.clone()].split('\n') {
            // An empty line keeps the space, for its height.
            let mark = quote_mark(line);
            add(at..at + if line == mark { mark.trim_end().len() } else { mark.len() }, HIDDEN);
            at += line.len() + 1;
        }
        if let Some(folded) = quote.folded {
            add(folded, HIDDEN);
        }
    }
    spans
}

/// Where the cursor goes instead of a place inside a hidden mark or line.
fn step_over(text: &str, mut cursor: usize, mut was: usize) -> usize {
    let quotes = quotes(text);
    // Out of a mark may lead into a folded quote, and back.
    for _ in 0..3 {
        let Some(quote) = quotes.iter().find(|q| q.range.start <= cursor && cursor <= q.range.end) else { break };
        if let Some(hidden) = quote.folded.as_ref().filter(|hidden| hidden.start < cursor && cursor <= hidden.end) {
            let down = was <= hidden.start && hidden.end < text.len();
            (was, cursor) = (cursor, if down { hidden.end + 1 } else { hidden.start });
            if down {
                continue;
            }
        }
        let line = text[..cursor].rfind('\n').map_or(0, |at| at + 1);
        let first = line + quote_mark(&text[line..]).len();
        if cursor >= first {
            break;
        }
        // Left from the first letter is the end of the line above.
        (was, cursor) = (cursor, if was == first && line > 0 { line - 1 } else { first });
        if cursor == first {
            break;
        }
    }
    cursor
}

#[derive(Clone, Copy, Debug, PartialEq)]
enum Action {
    Undo,
    Redo,
    Cut,
    Copy,
    Paste,
    Delete,
    SelectAll,
    /// Puts the marks around the selection, or takes them off.
    Mark(&'static str, &'static str),
    Mono,
    Quote,
    Link,
    Clear,
    NewLine,
    Backspace,
    DeleteForward,
}

const ACTIONS: [(&str, Action); 15] = [
    ("undo", Action::Undo),
    ("redo", Action::Redo),
    ("cut", Action::Cut),
    ("copy", Action::Copy),
    ("paste", Action::Paste),
    ("delete", Action::Delete),
    ("select-all", Action::SelectAll),
    ("bold", Action::Mark("**", "**")),
    ("italic", Action::Mark("__", "__")),
    ("underline", Action::Mark("<u>", "</u>")),
    ("strike", Action::Mark("~~", "~~")),
    ("spoiler", Action::Mark("||", "||")),
    ("mono", Action::Mono),
    ("quote", Action::Quote),
    ("link", Action::Link),
];

/// An entry of the field's menu.
pub fn menu_action(from: i32, to: i32, id: &str) {
    let action = ACTIONS.iter().find(|(name, _)| *name == id).map_or(Action::Clear, |(_, action)| *action);
    run(action, from.max(0) as usize, to.max(0) as usize);
}

/// Telegram Desktop's shortcuts, by the Latin or the Russian letter.
fn shortcut(key: &str, shift: bool) -> Option<Action> {
    let id = match (key.to_lowercase().as_str(), shift) {
        ("b" | "и", false) => "bold",
        ("i" | "ш", false) => "italic",
        ("u" | "г", false) => "underline",
        ("k" | "л", false) => "link",
        ("y" | "н", false) => "redo",
        ("x" | "ч", true) => "strike",
        ("m" | "ь", true) => "mono",
        ("p" | "з", true) => "spoiler",
        // Shift+. in the English, Russian and German layouts.
        ("." | ">" | "ю" | ":", true) => "quote",
        ("n" | "т", true) => return Some(Action::Clear),
        _ => return None,
    };
    ACTIONS.iter().find(|(name, _)| *name == id).map(|(_, action)| *action)
}

/// Keys that act differently in a quote.
fn key_action(key: &str, shift: bool) -> Option<Action> {
    let is = |k: slint::platform::Key| key == slint::SharedString::from(k).as_str();
    if is(slint::platform::Key::Return) && shift {
        Some(Action::NewLine)
    } else if is(slint::platform::Key::Backspace) {
        Some(Action::Backspace)
    } else if is(slint::platform::Key::Delete) && !shift {
        Some(Action::DeleteForward)
    } else {
        None
    }
}

/// False if the field should handle the key itself.
fn run(action: Action, from: usize, to: usize) -> bool {
    let Some(ui) = ui() else { return false };
    let text = ui.get_composer_text();
    let (Some(_), Some(_)) = (text.get(..from), text.get(from..to)) else { return false };
    let (new, anchor, cursor) = match action {
        Action::Undo | Action::Redo => {
            StyledText::next_edit(Err(action == Action::Redo));
            ui.invoke_edit_composer("edit".into(), from as i32, to as i32);
            return true;
        }
        Action::Cut | Action::Copy | Action::Paste | Action::SelectAll => {
            let name = ACTIONS.iter().find(|(_, a)| *a == action).map_or("", |(name, _)| name);
            ui.invoke_edit_composer(name.into(), from as i32, to as i32);
            return true;
        }
        Action::Delete => (format!("{}{}", &text[..from], &text[to..]), from, from),
        Action::Mark(open, close) => toggle(&text, from, to, open, close),
        Action::Mono if text[from..to].contains('\n') => toggle(&text, from, to, "```\n", "\n```"),
        Action::Mono => toggle(&text, from, to, "`", "`"),
        Action::Quote => {
            let mark = if quote_mark(&text[line_start(&text, from)..]).is_empty() { QUOTE } else { "" };
            let (new, end) = set_quote(&text, from, to, mark);
            (new, end, end)
        }
        Action::Clear => clear(&text, from, to),
        Action::Link => {
            ask_link(text.to_string(), from, to);
            return true;
        }
        Action::NewLine | Action::Backspace | Action::DeleteForward => match quote_key(&text, from, to, action) {
            Some((new, cursor)) => (new, cursor, cursor),
            None => return false,
        },
    };
    apply(&ui, &text, &new, anchor, cursor);
    true
}

/// Puts `new` in the field as one edit that can be undone.
fn apply(ui: &AppWindow, old: &str, new: &str, anchor: usize, cursor: usize) {
    let same = |(a, b): &(char, char)| a == b;
    let start: usize = old.chars().zip(new.chars()).take_while(same).map(|(c, _)| c.len_utf8()).sum();
    let ends = old[start..].chars().rev().zip(new[start..].chars().rev());
    let end: usize = ends.take_while(same).map(|(c, _)| c.len_utf8()).sum();
    EDITING.set(true);
    if old != new {
        StyledText::next_edit(Ok(new[start..new.len() - end].to_owned()));
        ui.invoke_edit_composer("edit".into(), start as i32, (old.len() - end) as i32);
    }
    ui.invoke_edit_composer("select".into(), anchor as i32, cursor as i32);
    EDITING.set(false);
    CURSOR.set(cursor);
}

fn line_start(text: &str, at: usize) -> usize {
    text[..at].rfind('\n').map_or(0, |at| at + 1)
}

/// Puts `mark` before the lines from byte `from` to `to` (and the rest of the
/// quote they are in) instead of their own mark; "" takes the quote off.
/// Returns the text and where these lines end.
fn set_quote(text: &str, from: usize, to: usize, mark: &str) -> (String, usize) {
    let line_of = |at: usize| text.bytes().take(at).filter(|b| *b == b'\n').count();
    let mut lines: Vec<String> = text.split('\n').map(str::to_owned).collect();
    let (mut first, mut last) = (line_of(from), line_of(to));
    let old = quote_mark(&lines[first]);
    if !old.is_empty() {
        while first > 0 && quote_mark(&lines[first - 1]) == old {
            first -= 1;
        }
        while lines.get(last + 1).is_some_and(|line| quote_mark(line) == old) {
            last += 1;
        }
    }
    for line in &mut lines[first..=last] {
        *line = format!("{mark}{}", &line[quote_mark(line).len()..]);
    }
    (lines.join("\n"), lines[..=last].join("\n").len())
}

/// Puts marks around the selection without the space at its ends, or takes
/// off the ones inside or around it.
fn toggle(text: &str, from: usize, to: usize, open: &str, close: &str) -> (String, usize, usize) {
    let selected = &text[from..to];
    let (from, to) = match selected.trim() {
        "" => (from, to),
        trimmed => {
            let from = from + selected.len() - selected.trim_start().len();
            (from, from + trimmed.len())
        }
    };
    let (before, selected, after) = (&text[..from], &text[from..to], &text[to..]);
    // "`" is not a part of "```".
    let whole = |rest: &str| open != "`" || !rest.ends_with('`');
    if let (Some(rest), Some(tail)) = (before.strip_suffix(open), after.strip_prefix(close))
        && whole(rest)
    {
        return (format!("{rest}{selected}{tail}"), rest.len(), rest.len() + selected.len());
    }
    if let Some(inner) = selected.strip_prefix(open).and_then(|s| s.strip_suffix(close)).filter(|inner| whole(inner)) {
        return (format!("{before}{inner}{after}"), from, from + inner.len());
    }
    let start = from + open.len();
    (format!("{before}{open}{selected}{close}{after}"), start, start + selected.len())
}

/// Takes all formatting off the selection and the lines it is in.
fn clear(text: &str, mut from: usize, mut to: usize) -> (String, usize, usize) {
    // Marks right around the selection belong to it.
    let marks = ACTIONS.iter().filter_map(|(_, action)| match action {
        Action::Mark(open, close) => Some((*open, *close)),
        _ => None,
    });
    let marks: Vec<_> = marks.chain([("```\n", "\n```"), ("`", "`")]).collect();
    while let Some((open, close)) =
        marks.iter().find(|(open, close)| text[..from].ends_with(open) && text[to..].starts_with(close))
    {
        from -= open.len();
        to += close.len();
    }
    let plain = markup::parse(&text[from..to]).0;
    let end = from + plain.len();
    let text = format!("{}{plain}{}", &text[..from], &text[to..]);
    if quote_mark(&text[line_start(&text, from)..]).is_empty() {
        return (text, from, end);
    }
    let (text, end) = set_quote(&text, from, end, "");
    (text, end, end)
}

/// What Shift+Enter, Backspace and Delete do at the edges of a quote's lines.
fn quote_key(text: &str, from: usize, to: usize, action: Action) -> Option<(String, usize)> {
    let quotes = quotes(text);
    let inside = |at: usize| quotes.iter().find(|q| q.range.start <= at && at <= q.range.end);
    let line = line_start(text, from);
    let mark = quote_mark(&text[line..]);
    // The line break to delete, and the end of the mark after it.
    let joined = |at: usize| (text[..at].to_owned() + &text[at + 1 + quote_mark(&text[at + 1..]).len()..], at);
    let unfold = |q: &Quote| {
        let (text, end) = set_quote(text, q.range.start, q.range.start, QUOTE);
        (text, end)
    };
    match action {
        Action::NewLine => {
            let quote = inside(from).filter(|_| from >= line + mark.len() && !mark.is_empty())?;
            if quote.folded.is_some() {
                return Some(unfold(quote));
            }
            // An empty line ends the quote.
            if from == to && &text[line..text[from..].find('\n').map_or(text.len(), |end| from + end)] == mark {
                return Some((text[..line].to_owned() + &text[line + mark.len()..], line));
            }
            Some((format!("{}\n{mark}{}", &text[..from], &text[to..]), from + 1 + mark.len()))
        }
        _ if from != to => None,
        Action::Backspace => {
            if let Some(quote) = from.checked_sub(1).and_then(inside)
                && quote.folded.is_some()
                && quote.range.end == from - 1
            {
                return Some(unfold(quote));
            }
            let quote = inside(from).filter(|_| from == line + mark.len())?;
            Some(if line > quote.range.start {
                joined(line - 1)
            } else {
                (set_quote(text, from, from, "").0, line)
            })
        }
        Action::DeleteForward => {
            let next = inside(from + 1).filter(|_| text[from..].starts_with('\n'))?;
            Some(if next.folded.is_some() { unfold(next) } else { joined(from) })
        }
        _ => None,
    }
}

/// Asks for the address of a link on the selected text.
fn ask_link(text: String, from: usize, to: usize) {
    menus::prompt(&tr!("Add Link"), &tr!("Address"), &tr!("Add"), move |url| {
        let Some(ui) = ui() else { return };
        let url = url.trim();
        // The chat, and so the text, may have changed meanwhile.
        if url.is_empty() || ui.get_composer_text() != text.as_str() {
            return;
        }
        let label = if from == to { url } else { &text[from..to] };
        let new = format!("{}[{label}]({url}){}", &text[..from], &text[to..]);
        let cursor = new.len() - (text.len() - to);
        apply(&ui, &text, &new, cursor, cursor);
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn quotes_lines() {
        assert_eq!(set_quote("a\nb\nc", 2, 5, QUOTE), ("a\n> b\n> c".into(), 9));
        // The whole quote around the cursor changes.
        assert_eq!(set_quote("> a\n> b\nc", 6, 6, COLLAPSED_QUOTE), (">> a\n>> b\nc".into(), 9));
        assert_eq!(set_quote(">> a\n>> b", 0, 0, ""), ("a\nb".into(), 3));
    }

    #[test]
    fn finds_quotes_but_not_in_code() {
        let found = |text| quotes(text).into_iter().map(|q| (q.range, q.folded)).collect::<Vec<_>>();
        assert_eq!(found("a\n> b\n> c\n>> d\n> "), [(2..9, None), (10..14, None), (15..17, None)]);
        assert_eq!(found(">> a\n>> b\n>> c\n>> d\n>> e\nf"), [(0..24, Some(14..24))]);
        assert_eq!(found("```\n> a\n```"), []);
        assert_eq!(found("a > b"), []);
    }

    #[test]
    fn marks_toggle() {
        assert_eq!(toggle("a bc d", 1, 5, "**", "**"), ("a **bc** d".into(), 4, 6));
        assert_eq!(toggle("a **bc** d", 4, 6, "**", "**"), ("a bc d".into(), 2, 4));
        assert_eq!(toggle("a **bc** d", 2, 8, "**", "**"), ("a bc d".into(), 2, 4));
        assert_eq!(toggle("я", 2, 2, "<u>", "</u>"), ("я<u></u>".into(), 5, 5));
        assert_eq!(toggle("я`b`", 3, 4, "`", "`"), ("яb".into(), 2, 3));
        assert_eq!(toggle("```b```", 3, 4, "`", "`"), ("````b````".into(), 4, 5));
    }

    #[test]
    fn clears_formatting() {
        assert_eq!(clear("a **__b__** c", 6, 7), ("a b c".into(), 2, 3));
        assert_eq!(clear("> **a**\n> b", 2, 11), ("a\nb".into(), 3, 3));
        assert_eq!(clear("[a](x.org) `b`", 0, 14), ("a b".into(), 0, 3));
    }

    #[test]
    fn cursor_steps_over_marks_and_folded_lines() {
        // "> a", "> b": left from "b" is after "a", right from there is "b".
        assert_eq!(step_over("> a\n> b", 5, 6), 3);
        assert_eq!(step_over("> a\n> b", 4, 3), 6);
        assert_eq!(step_over("> a\n> b", 0, 6), 2);
        assert_eq!(step_over("> a\n> b", 1, 2), 2);
        let folded = ">> a\n>> b\n>> c\n>> d\n> e";
        assert_eq!(step_over(folded, 15, 14), 22);
        assert_eq!(step_over(folded, 21, 22), 14);
        assert_eq!(step_over(&folded[..19], 15, 14), 14);
    }

    #[test]
    fn keys_in_a_quote() {
        let key = |text: &str, at, action| quote_key(text, at, at, action);
        assert_eq!(key("> ab", 3, Action::NewLine), Some(("> a\n> b".into(), 6)));
        assert_eq!(key("> a\n> ", 6, Action::NewLine), Some(("> a\n".into(), 4)));
        assert_eq!(key("a", 1, Action::NewLine), None);
        assert_eq!(key("> a\n> b", 6, Action::Backspace), Some(("> ab".into(), 3)));
        assert_eq!(key("> a\n> b", 2, Action::Backspace), Some(("a\nb".into(), 0)));
        assert_eq!(key("> a", 3, Action::Backspace), None);
        assert_eq!(key("> a\n> b", 3, Action::DeleteForward), Some(("> ab".into(), 3)));
        assert_eq!(key(">> a\n>> b\n>> c\n>> d\ne", 20, Action::Backspace), Some(("> a\n> b\n> c\n> d\ne".into(), 15)));
    }

    #[test]
    fn styles_follow_the_marks() {
        let of = |text| styles(text).into_iter().map(|s| (s.range, s.style)).collect::<Vec<_>>();
        assert_eq!(of("a*b"), []);
        assert_eq!(of("я **b**"), [(5..6, Style::Strong), (3..5, DIM), (6..8, DIM)]);
        assert_eq!(of("> a\n> "), [(0..2, DIM), (3..6, DIM), (0..2, HIDDEN), (4..5, HIDDEN)]);
    }

    /// No text or place in it may panic.
    #[test]
    fn survives_any_text() {
        let bits = ["> ", ">> ", "\n", "я", "**", "`", "```", "<u>", "</u>", "[a](b.c)", " "];
        for a in bits {
            for b in bits {
                for c in bits {
                    let text = format!("{a}{b}{c}{a}\n{b}");
                    for span in styles(&text) {
                        assert!(text.is_char_boundary(span.range.start) && text.is_char_boundary(span.range.end));
                    }
                    let places: Vec<usize> = (0..=text.len()).filter(|&at| text.is_char_boundary(at)).collect();
                    for &at in &places {
                        assert!(text.is_char_boundary(step_over(&text, at, at + 1)));
                        for action in [Action::NewLine, Action::Backspace, Action::DeleteForward] {
                            quote_key(&text, at, at, action);
                        }
                        clear(&text, at, text.len());
                        toggle(&text, 0, at, "`", "`");
                    }
                }
            }
        }
    }
}
