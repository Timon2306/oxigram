//! Vim-like keys. This module only decides what a key means; the window
//! (`run-vim` in app.slint) does it. Keys arrive here only when no text field
//! took them, so typing is never affected. Clicking is done with link hints
//! (`f`, see hints.rs); the keys here are for moving around and playback.

use std::cell::RefCell;

use slint::platform::{PointerEventButton, WindowEvent};
use slint::{ComponentHandle, LogicalPosition};

use crate::{AppWindow, VimAction, hints};

/// What is on screen, as sent by app.slint.
const VIEWER: &str = "viewer";
const OVERLAY: &str = "overlay";
const CHAT: &str = "chat";

/// Keys typed so far: a count ("5j") and a two-key prefix ("g", "z").
#[derive(Default)]
struct Pending {
    count: u32,
    prefix: Option<char>,
}

impl Pending {
    /// The action and its count (0 when none was typed). `None`: the key is
    /// not ours. An empty name: the key is taken, more are expected.
    fn feed(&mut self, context: &str, key: char, ctrl: bool) -> Option<(&'static str, u32)> {
        let key = latin(key);
        if ctrl {
            let name = match key.to_ascii_lowercase() {
                'd' | '\u{4}' => "half-down",
                'u' | '\u{15}' => "half-up",
                _ => return None,
            };
            return Some(self.done(name));
        }
        if key.is_ascii_digit() && self.prefix.is_none() && (key != '0' || self.count > 0) {
            self.count = (self.count * 10 + key.to_digit(10)?).min(999);
            return Some(("", 0));
        }
        if let Some(prefix) = self.prefix.take() {
            let name = match (prefix, key) {
                ('g', 'g') => "top",
                ('g', 't') => "folder-next",
                ('g', 'T') => "folder-prev",
                ('g', 'i') => "insert",
                ('z', 'i') => "zoom-in",
                ('z', 'o') => "zoom-out",
                ('z', '0') => "zoom-reset",
                _ => "",
            };
            return Some(self.done(name));
        }
        let name = match (context, key) {
            (_, '?') => "help",
            (_, 'f') => "hint",
            (_, 'F') => "hint-menu",
            (_, 'q') => "back",
            (VIEWER, 'h') => "left",
            (VIEWER, 'l') => "right",
            (VIEWER, 'j') => "down",
            (VIEWER, 'k') => "up",
            (VIEWER, '+' | '=') => "zoom-in",
            (VIEWER, '-') => "zoom-out",
            (VIEWER, '0') => "zoom-reset",
            (VIEWER, ' ') => "play",
            (VIEWER, 'm') => "mute",
            (VIEWER, 's') => "save",
            (OVERLAY, 'h') => "back",
            (OVERLAY, 'g' | 'z') => return self.wait(key),
            (VIEWER, 'z') => return self.wait(key),
            (OVERLAY, 'j') => "down",
            (OVERLAY, 'k') => "up",
            (VIEWER | OVERLAY, _) => return None,
            (_, 'g' | 'z') => return self.wait(key),
            (_, 'j') => "down",
            (_, 'k') => "up",
            (_, 'd') => "half-down",
            (_, 'u') => "half-up",
            (_, 'G') => "bottom",
            (_, 'J') => "chat-next",
            (_, 'K') => "chat-prev",
            (_, 'o') => "find-chat",
            (_, 'H') => "history-back",
            (_, 'L') => "history-forward",
            (CHAT, '/') => "find-message",
            (_, '/') => "find-chat",
            (CHAT, 'i' | 'a') => "insert",
            (CHAT, 'e') => "edit-last",
            (_, ' ') => "play",
            (_, 'h') => "seek-back",
            (_, 'l') => "seek-forward",
            (_, '[') => "track-prev",
            (_, ']') => "track-next",
            (_, '+' | '=') => "volume-up",
            (_, '-') => "volume-down",
            (_, 'R') => "repeat",
            (_, 'x') => "stop",
            _ => {
                *self = Self::default();
                return None;
            }
        };
        Some(self.done(name))
    }

    fn wait(&mut self, prefix: char) -> Option<(&'static str, u32)> {
        self.prefix = Some(prefix);
        Some(("", 0))
    }

    fn done(&mut self, name: &'static str) -> (&'static str, u32) {
        let count = std::mem::take(self).count;
        (name, count)
    }
}

/// The key at the same place in the Latin layout, so the keys work with the
/// Russian and Ukrainian layouts on. '.' and ',' stay: "/" and "?" in the
/// Russian layout.
pub(crate) fn latin(key: char) -> char {
    const CYRILLIC: &str = "йцукенгшщзфывапролджячсмитьхъіЙЦУКЕНГШЩЗФЫВАПРОЛДЖЯЧСМИТЬХЪІ.,";
    const LATIN: &str = "qwertyuiopasdfghjkl;zxcvbnm[]sQWERTYUIOPASDFGHJKL:ZXCVBNM{}S/?";
    CYRILLIC.chars().position(|c| c == key).and_then(|i| LATIN.chars().nth(i)).unwrap_or(key)
}

fn action(name: &str, count: u32) -> VimAction {
    VimAction { name: name.into(), count: count as i32 }
}

fn single(text: &str) -> Option<char> {
    let mut chars = text.chars();
    match (chars.next(), chars.next()) {
        (key, None) => key,
        _ => None,
    }
}

/// The buttons that need the pointer: done here, the rest goes to the window.
fn perform(ui: &AppWindow, name: &str) -> bool {
    let button = match name {
        "hint" => return { hints::start(ui, false); true },
        "hint-menu" => return { hints::start(ui, true); true },
        "history-back" => PointerEventButton::Back,
        "history-forward" => PointerEventButton::Forward,
        _ => return false,
    };
    let size = ui.window().size().to_logical(ui.window().scale_factor());
    hints::click(ui, (size.width / 2.0, size.height / 2.0), button);
    true
}

pub fn wire(window: &AppWindow) {
    let pending = RefCell::new(Pending::default());
    let weak = window.as_weak();
    window.on_vim_key(move |context, text, ctrl| {
        let Some(key) = single(&text) else { return action("-", 0) };
        let Some((name, count)) = pending.borrow_mut().feed(&context, key, ctrl) else {
            return action("-", 0);
        };
        match weak.upgrade() {
            Some(ui) if perform(&ui, name) => action("", 0),
            _ => action(name, count),
        }
    });
    let weak = window.as_weak();
    window.on_hint_key(move |text| {
        let Some(ui) = weak.upgrade() else { return };
        // Esc arrives as "", Shift and the other bare modifiers are ignored.
        match single(&text) {
            Some('\u{8}') => hints::key(&ui, Some('\u{8}')),
            Some(key) if !key.is_control() => hints::key(&ui, Some(latin(key))),
            Some(_) => {}
            None => hints::key(&ui, None),
        }
    });
    let weak = window.as_weak();
    window.on_vim_wheel(move |delta| {
        let Some(ui) = weak.upgrade() else { return };
        let size = ui.window().size().to_logical(ui.window().scale_factor());
        let position = LogicalPosition::new(size.width / 2.0, size.height / 2.0);
        ui.window().dispatch_event(WindowEvent::PointerScrolled { position, delta_x: 0.0, delta_y: delta });
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    fn keys(context: &str, typed: &str) -> Vec<(&'static str, u32)> {
        let mut pending = Pending::default();
        typed
            .chars()
            .filter_map(|c| pending.feed(context, c, false))
            .filter(|(name, _)| !name.is_empty())
            .collect()
    }

    #[test]
    fn counts_and_prefixes() {
        assert_eq!(keys("chat", "j12kggG"), [("down", 0), ("up", 12), ("top", 0), ("bottom", 0)]);
        assert_eq!(keys("list", "2gtgi"), [("folder-next", 2), ("insert", 0)]);
        assert_eq!(keys("chat", "gxj"), [("down", 0)]);
    }

    #[test]
    fn contexts() {
        assert_eq!(keys("viewer", "h+ "), [("left", 0), ("zoom-in", 0), ("play", 0)]);
        assert_eq!(keys("overlay", "2jfq"), [("down", 2), ("hint", 0), ("back", 0)]);
        assert_eq!(keys("list", "i/"), [("find-chat", 0)]);
    }

    #[test]
    fn other_layouts() {
        assert_eq!(keys("chat", "оПш."), [("down", 0), ("bottom", 0), ("insert", 0), ("find-message", 0)]);
    }
}
