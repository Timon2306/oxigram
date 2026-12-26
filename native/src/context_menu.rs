//! Right-click menus, drawn by the window itself rather than by the platform.

use slint::{ModelRc, VecModel};

use crate::{AppWindow, MenuEntry, menus, messages, with_app};
use oxigram_core::tr;

// 24x24 stroke icons, the same paths as the web client's context menu.
pub(crate) const OPEN: &str = "M5 12h14M13 6l6 6-6 6";
const PIN: &str = "M9 4h6l-1 6 3 3v2H7v-2l3-3-1-6zM12 15v5";
const UNPIN: &str = "M9 4h6l-1 6 3 3v2H7v-2l3-3-1-6zM12 15v5M4 4l16 16";
const READ: &str = "M3 12.5l4 4 7-9M11 15l2 2 8-10";
const UNREAD: &str = "M12 7a5 5 0 1 0 0 10 5 5 0 0 0 0-10z";
const ARCHIVE: &str = "M4 5h16v4H4zM5 9v10h14V9M10 13h4";
const UNARCHIVE: &str = "M4 5h16v4H4zM5 9v10h14V9M12 17v-5M9.5 14.5 12 12l2.5 2.5";
const CLEAR: &str = "M5 7h14M10 7V4h4v3M7 7l1 13h8l1-13M10 11v6M14 11v6";
const DELETE: &str = "M5 7h14M10 7V4h4v3M7 7l1 13h8l1-13";
const LEAVE: &str = "M10 4H5v16h5M14 8l4 4-4 4M18 12H9";
const REPLY: &str = "M10 7 4 12l6 5v-3c5 0 8 1 10 5 0-6-3-10-10-10V7z";
/// A text cursor between selection handles.
const SELECT: &str = "M9 4h6M9 20h6M12 4v16";
pub(crate) const COPY: &str = "M8 8h11v12H8zM5 16V4h11";
/// Lines beside a bar.
const QUOTE: &str = "M5 5v14M10 7h9M10 12h9M10 17h6";
const UNDO: &str = "M8 5 4 9l4 4M4 9h10a5 5 0 0 1 0 10h-4";
const REDO: &str = "M16 5l4 4-4 4M20 9H10a5 5 0 0 0 0 10h4";
const CUT: &str = "M6 9a3 3 0 1 0 0-6 3 3 0 0 0 0 6zM6 21a3 3 0 1 0 0-6 3 3 0 0 0 0 6zM8.2 8.2 20 20M8.2 15.8 20 4";
const PASTE: &str = "M9 4h6v4H9zM9 6H5v15h14V6h-4";
const FORMAT: &str = "M5 7V5h14v2M12 5v14M9 19h6";
const BOLD: &str = "M7 5h6a3.5 3.5 0 0 1 0 7H7zM7 12h7a3.5 3.5 0 0 1 0 7H7z";
const ITALIC: &str = "M10 5h8M6 19h8M14 5l-4 14";
const UNDERLINE: &str = "M7 4v7a5 5 0 0 0 10 0V4M6 20h12";
const STRIKE: &str = "M4 12h16M16.5 7.5C16 6 14.300 5 12 5 9.500 5 7.500 6.200 7.500 8.300c0 1 .5 2 1.500 2.700M7.500 16c.4 1.800 2.200 3 4.500 3 2.700 0 4.700-1.300 4.700-3.500 0-.5-.1-1-.3-1.500";
const MONO: &str = "M9 8l-5 4 5 4M15 8l5 4-5 4";
const SPOILER: &str = "M4 12s3-6 8-6 8 6 8 6-3 6-8 6-8-6-8-6zM5 4l14 16";
const CLEAR_FORMAT: &str = "M5 7V5h14v2M12 5 9 19M7 19h5M15 15l5 5M20 15l-5 5";
const LINK: &str = "M10 13a5 5 0 0 0 7.54.54l3-3a5 5 0 0 0-7.07-7.07l-1.72 1.71M14 11a5 5 0 0 0-7.54-.54l-3 3a5 5 0 0 0 7.07 7.07l1.71-1.71";
const EDIT: &str = "M4 20h4L19 9l-4-4L4 16v4zM13 7l4 4";
pub(crate) const FORWARD: &str = "M14 7l6 5-6 5v-3c-5 0-8 1-10 5 0-6 3-10 10-10V7z";
/// A ticked circle.
const CHOOSE: &str = "M12 3a9 9 0 1 0 0 18 9 9 0 0 0 0-18zM8 12.5l3 3 5-6";
pub(crate) const SAVE: &str = "M12 4v11M7 10l5 5 5-5M5 19h14";
const MUTE: &str = "M11 5 6 9H3v6h3l5 4V5zM16 9l5 6M21 9l-5 6";
const UNMUTE: &str = "M11 5 6 9H3v6h3l5 4V5zM15.5 8.5a5 5 0 0 1 0 7M18.5 5.5a9 9 0 0 1 0 13";

/// What the open menu acts on.
#[derive(Clone, Copy)]
pub(crate) enum MenuTarget {
    /// A chat in the list, by peer ID.
    Dialog(i64),
    /// A message of the open chat.
    Message(i32),
    /// The picture open in the viewer, by message ID.
    Viewer(i32),
    /// A folder tab (1-based index; 0 is "All Chats").
    Folder(i32),
    /// The message field: the selection, in bytes of its text.
    Composer(i32, i32),
}

pub(crate) fn entry(id: &str, label: &str, icon: &str) -> MenuEntry {
    MenuEntry { id: id.into(), label: label.into(), icon: icon.into(), ..Default::default() }
}

fn danger(id: &str, label: &str, icon: &str) -> MenuEntry {
    MenuEntry { danger: true, ..entry(id, label, icon) }
}

fn separator() -> MenuEntry {
    entry("-", "", "")
}

pub(crate) fn show(items: Vec<MenuEntry>, target: MenuTarget, x: f32, y: f32) {
    with_app(|app| {
        app.menu_target = Some(target);
        if let Some(ui) = app.ui.upgrade() {
            ui.set_menu_items(ModelRc::new(VecModel::from(items)));
            // The quick reactions row belongs to message menus only.
            ui.set_menu_reactions(ModelRc::default());
            ui.set_menu_more(ModelRc::default());
            ui.set_menu_x(x);
            ui.set_menu_y(y);
            ui.set_menu_open(true);
        }
    });
}

pub fn wire(ui: &AppWindow) {
    ui.on_dialog_menu(|index, x, y| {
        let found = with_app(|app| {
            let peer = app.shown.get(index as usize).copied()?;
            app.dialog(peer).cloned()
        })
        .flatten();
        let Some(d) = found else { return };
        let mut items = vec![
            entry("open", &tr!("Open"), OPEN),
            if d.pinned { entry("pin", &tr!("Unpin"), UNPIN) } else { entry("pin", &tr!("Pin"), PIN) },
            if d.unread > 0 {
                entry("read", &tr!("Mark as Read"), READ)
            } else {
                entry("unread", &tr!("Mark as Unread"), UNREAD)
            },
            if d.archived { entry("archive", &tr!("Unarchive"), UNARCHIVE) } else { entry("archive", &tr!("Archive"), ARCHIVE) },
        ];
        if d.kind != "saved" {
            items.push(if d.muted {
                entry("mute", &tr!("Unmute"), UNMUTE)
            } else {
                entry("mute", &tr!("Mute"), MUTE)
            });
        }
        items.push(entry("export", &tr!("Export chat"), SAVE));
        if crate::hidden::has_passcode() {
            let label = if crate::hidden::is_hidden(d.id) {
                tr!("Unhide chat")
            } else {
                tr!("Hide chat")
            };
            items.push(entry("hidden-toggle", &label, PIN));
        }
        items.push(separator());
        if d.kind != "channel" {
            items.push(danger("clear", &tr!("Clear History"), CLEAR));
        }
        items.push(match d.kind.as_str() {
            "group" => danger("delete", &tr!("Leave Group"), LEAVE),
            "channel" => danger("delete", &tr!("Leave Channel"), LEAVE),
            _ => danger("delete", &tr!("Delete Chat"), DELETE),
        });
        show(items, MenuTarget::Dialog(d.id), x, y);
    });

    ui.on_message_menu(|id, x, y| {
        let found = with_app(|app| {
            let m = app.messages.iter().find(|m| m.id == id).cloned()?;
            let can_post = app.chat.and_then(|peer| app.dialog(peer)).is_none_or(|d| d.can_post);
            Some((m, can_post))
        })
        .flatten();
        let Some((m, can_post)) = found else { return };
        // A channel read by a subscriber: only reading actions make sense.
        let mut items = Vec::new();
        if can_post {
            items.push(entry("reply", &tr!("Reply"), REPLY));
        }
        if m.kind == "photo" && m.playable {
            items.push(entry("copy-image", &tr!("Copy Image"), COPY));
        }
        if !m.text.is_empty() {
            items.push(entry("copy", &tr!("Copy Text"), COPY));
            items.push(entry("select", &tr!("Select Text"), SELECT));
        }
        if can_post && m.outgoing && m.kind == "text" {
            items.push(entry("edit", &tr!("Edit"), EDIT));
        }
        if can_post {
            items.push(entry("pin", &tr!("Pin"), PIN));
        }
        if m.peer_id <= -1_000_000_000_000 {
            items.push(entry("copy-msg-link", &tr!("Copy Message Link"), LINK));
        }
        items.extend(crate::files::menu_entries(&m));
        // One entry per link (up to three), with the address when several.
        let message_links = crate::links::links(&m);
        for (index, link) in message_links.iter().take(3).enumerate() {
            let label = if message_links.len() == 1 {
                tr!("Copy Link")
            } else {
                let short: String = link.copy.chars().take(28).collect();
                let more = if link.copy.chars().count() > 28 { "…" } else { "" };
                tr!("Copy: {}", format!("{short}{more}"))
            };
            items.push(entry(&format!("link-{index}"), &label, COPY));
        }
        items.push(entry("forward", &tr!("Forward"), FORWARD));
        items.push(entry("choose", &tr!("Select"), CHOOSE));
        if can_post {
            items.push(separator());
            items.push(danger("delete", &tr!("Delete"), DELETE));
        }
        show(items, MenuTarget::Message(id), x, y);
        if let Some(ui) = crate::ui() {
            crate::reactions::fill_menu(&ui, id);
        }
    });

    ui.on_composer_menu(|anchor, cursor, x, y| {
        let Some(ui) = crate::ui() else { return };
        let (from, to) = (anchor.min(cursor), anchor.max(cursor));
        let (selected, empty) = (from != to, ui.get_composer_text().is_empty());
        let item = |id: &str, label: String, icon, keys: &str, enabled: bool| MenuEntry {
            // As they are called on a Mac.
            keys: if cfg!(target_os = "macos") { keys.replace("Ctrl", "Cmd") } else { keys.into() }.into(),
            disabled: !enabled,
            ..entry(id, &label, icon)
        };
        let redo = if cfg!(target_os = "macos") { "Ctrl+Shift+Z" } else { "Ctrl+Y" };
        let items = vec![
            item("undo", tr!("Undo"), UNDO, "Ctrl+Z", true),
            item("redo", tr!("Redo"), REDO, redo, true),
            separator(),
            item("cut", tr!("Cut"), CUT, "Ctrl+X", selected),
            item("copy", tr!("Copy"), COPY, "Ctrl+C", selected),
            item("paste", tr!("Paste"), PASTE, "Ctrl+V", true),
            item("delete", tr!("Delete"), DELETE, "", selected),
            separator(),
            MenuEntry { more: true, ..item("format", tr!("Formatting"), FORMAT, "", !empty) },
            separator(),
            item("select-all", tr!("Select All"), SELECT, "Ctrl+A", !empty),
        ];
        let formats = vec![
            item("bold", tr!("Bold"), BOLD, "Ctrl+B", true),
            item("italic", tr!("Italic"), ITALIC, "Ctrl+I", true),
            item("underline", tr!("Underline"), UNDERLINE, "Ctrl+U", true),
            item("strike", tr!("Strikethrough"), STRIKE, "Ctrl+Shift+X", true),
            item("quote", tr!("Quote"), QUOTE, "Ctrl+Shift+.", true),
            item("mono", tr!("Monospace"), MONO, "Ctrl+Shift+M", true),
            item("spoiler", tr!("Spoiler"), SPOILER, "Ctrl+Shift+P", true),
            separator(),
            item("link", tr!("Add Link"), LINK, "Ctrl+K", true),
            separator(),
            item("clear", tr!("Plain Text"), CLEAR_FORMAT, "Ctrl+Shift+N", selected),
        ];
        show(items, MenuTarget::Composer(from, to), x, y);
        ui.set_menu_more(ModelRc::new(VecModel::from(formats)));
    });

    ui.on_menu_pick(|id| {
        let target = with_app(|app| app.menu_target.take()).flatten();
        match target {
            Some(MenuTarget::Dialog(peer)) => menus::dialog_action(peer, id.as_str()),
            Some(MenuTarget::Message(message)) if id == "copy-image" => crate::pictures::copy_message_image(message),
            Some(MenuTarget::Message(message)) if id == "choose" => crate::select::start(message),
            Some(MenuTarget::Message(message)) if id.starts_with("file-") => crate::files::menu_action(message, id.as_str()),
            Some(MenuTarget::Message(message)) if id.starts_with("link-") => crate::links::copy_link(message, id.as_str()),
            Some(MenuTarget::Message(message)) => messages::message_action(message, id),
            Some(MenuTarget::Viewer(message)) => crate::pictures::viewer_action(message, id.as_str()),
            Some(MenuTarget::Folder(index)) => crate::folders::menu_action(index, id.as_str()),
            Some(MenuTarget::Composer(from, to)) => crate::composer::menu_action(from, to, id.as_str()),
            None => {}
        }
    });
}
