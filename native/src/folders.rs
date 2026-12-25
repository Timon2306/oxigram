//! Chat folders (Telegram's dialog filters) as tabs above the chat list.
//! Same rules as `inFolder` in `src/lib/ipc.ts` of the WebView build; the
//! chosen tab is remembered in `native-folder` next to the settings.

use std::cell::RefCell;

use oxigram_core::chats::{self, Folder};
use oxigram_core::store::chats::DialogRow;
use oxigram_core::tr;
use slint::{ModelRc, VecModel};

use crate::{AppWindow, FolderTab, run, tg, ui, with_app};

const FILE: &str = "native-folder";
const ORDER_FILE: &str = "native-folder-order.json";

struct State {
    list: Vec<Folder>,
    /// Original server order so "Reset order" can restore it.
    server_order: Vec<i32>,
    /// 0 is "Все чаты".
    active: i32,
}

thread_local! {
    static STATE: RefCell<State> = RefCell::new(State { list: Vec::new(), server_order: Vec::new(), active: load_active() });
}

fn load_order() -> Vec<i32> {
    crate::settings::dir()
        .and_then(|dir| std::fs::read_to_string(dir.join(ORDER_FILE)).ok())
        .and_then(|text| serde_json::from_str(&text).ok())
        .unwrap_or_default()
}

fn save_order(ids: &[i32]) {
    if let Some(dir) = crate::settings::dir()
        && let Ok(text) = serde_json::to_string(ids)
    {
        let _ = std::fs::write(dir.join(ORDER_FILE), text);
    }
}

fn clear_order() {
    if let Some(dir) = crate::settings::dir() {
        let _ = std::fs::remove_file(dir.join(ORDER_FILE));
    }
}

/// Reorders `folders` so IDs listed in `order` come first in that order.
/// Any folders not present in `order` keep their original relative order after.
pub fn apply_order(folders: &mut Vec<Folder>, order: &[i32]) {
    if order.is_empty() {
        return;
    }
    folders.sort_by_key(|f| order.iter().position(|&id| id == f.id).unwrap_or(usize::MAX));
}

fn load_active() -> i32 {
    crate::settings::dir()
        .and_then(|dir| std::fs::read_to_string(dir.join(FILE)).ok())
        .and_then(|text| text.trim().parse().ok())
        .unwrap_or(0)
}

fn save_active(id: i32) {
    if let Some(dir) = crate::settings::dir() {
        let _ = std::fs::write(dir.join(FILE), id.to_string());
    }
}

/// Whether a chat belongs to a folder.
pub fn in_folder(dialog: &DialogRow, folder: &Folder) -> bool {
    if folder.exclude.contains(&dialog.id) {
        return false;
    }
    if folder.include.contains(&dialog.id) {
        return true;
    }
    if folder.exclude_archived && dialog.archived {
        return false;
    }
    if folder.exclude_muted && dialog.muted {
        return false;
    }
    if folder.exclude_read && dialog.unread == 0 {
        return false;
    }
    match dialog.kind.as_str() {
        "user" if dialog.bot => folder.bots,
        "user" if dialog.contact => folder.contacts,
        "user" => folder.non_contacts,
        "group" => folder.groups,
        "channel" => folder.channels,
        _ => false,
    }
}

/// The folder whose chats the list shows now; none for "Все чаты" (or when
/// the remembered folder no longer exists).
fn with_active<R>(f: impl FnOnce(Option<&Folder>) -> R) -> R {
    STATE.with(|state| {
        let state = state.borrow();
        f(state.list.iter().find(|folder| folder.id == state.active))
    })
}

/// Whether the main list (not the archive, not a search) shows this chat.
pub fn keep(dialog: &DialogRow) -> bool {
    with_active(|folder| match folder {
        Some(folder) => in_folder(dialog, folder),
        None => !dialog.archived,
    })
}

/// "Все чаты" is the one showing, so the archive row belongs to the list.
pub fn is_all() -> bool {
    with_active(|folder| folder.is_none())
}

/// Redraws the tabs and their unread counters (chats with unread messages,
/// not muted ones, as in the WebView build).
pub fn refresh_tabs(ui: &AppWindow, dialogs: &[DialogRow]) {
    let tabs: Vec<FolderTab> = STATE.with(|state| {
        let state = state.borrow();
        if state.list.is_empty() {
            return Vec::new();
        }
        let current = state.list.iter().any(|f| f.id == state.active);
        let mut tabs = vec![FolderTab { title: tr!("All Chats").into(), unread: 0, on: !current }];
        for folder in &state.list {
            let unread = dialogs
                .iter()
                .filter(|d| d.unread > 0 && !d.muted && in_folder(d, folder))
                .count();
            tabs.push(FolderTab {
                title: folder.title.as_str().into(),
                unread: unread as i32,
                on: current && folder.id == state.active,
            });
        }
        tabs
    });
    ui.set_folder_tabs(ModelRc::new(VecModel::from(tabs)));
    ui.set_folder_all(is_all());
}

/// Fetches the folders once the account is ready.
pub fn load() {
    let me = with_app(|app| app.me_id).unwrap_or(0);
    run(async move { chats::folders(tg(), me).await }, |found| {
        let Ok(mut list) = found else { return };
        let server_order: Vec<i32> = list.iter().map(|f| f.id).collect();
        apply_order(&mut list, &load_order());
        STATE.with(|state| {
            let mut state = state.borrow_mut();
            state.server_order = server_order;
            state.list = list;
        });
        with_app(|app| app.refresh_dialogs());
    });
}

/// Forgets everything (sign-out).
pub fn clear() {
    STATE.with(|state| {
        let mut state = state.borrow_mut();
        state.list.clear();
        state.server_order.clear();
    });
}

pub(crate) fn menu_action(index: i32, action: &str) {
    let changed = STATE.with(|state| {
        let mut state = state.borrow_mut();
        let pos = usize::try_from(index.saturating_sub(1)).ok()?;
        if pos >= state.list.len() {
            return None;
        }
        match action {
            "folder-left" if pos > 0 => {
                state.list.swap(pos - 1, pos);
                let ids: Vec<i32> = state.list.iter().map(|f| f.id).collect();
                save_order(&ids);
                Some(())
            }
            "folder-right" if pos + 1 < state.list.len() => {
                state.list.swap(pos, pos + 1);
                let ids: Vec<i32> = state.list.iter().map(|f| f.id).collect();
                save_order(&ids);
                Some(())
            }
            "folder-reset" => {
                let server = state.server_order.clone();
                apply_order(&mut state.list, &server);
                clear_order();
                Some(())
            }
            _ => None,
        }
    });
    if changed.is_some() {
        with_app(|app| app.refresh_dialogs());
    }
}

pub fn wire(window: &AppWindow) {
    window.on_pick_folder(|index| {
        let changed = STATE.with(|state| {
            let mut state = state.borrow_mut();
            let id = if index <= 0 { 0 } else { state.list.get(index as usize - 1).map_or(0, |f| f.id) };
            let changed = state.active != id;
            state.active = id;
            if changed {
                save_active(id);
            }
            changed
        });
        if changed {
            with_app(|app| app.refresh_dialogs());
            if let Some(ui) = ui() {
                ui.invoke_scroll_dialogs_top();
            }
        }
    });
    window.on_folder_menu(|index, x, y| {
        if index <= 0 {
            return;
        }
        let Some((pos, len)) = STATE.with(|state| {
            let list = &state.borrow().list;
            let pos = usize::try_from(index - 1).ok()?;
            (pos < list.len()).then_some((pos, list.len()))
        }) else {
            return;
        };
        let mut items = Vec::new();
        if pos > 0 {
            items.push(crate::context_menu::entry("folder-left", &tr!("Move left"), "M15 5l-7 7 7 7"));
        }
        if pos + 1 < len {
            items.push(crate::context_menu::entry("folder-right", &tr!("Move right"), "M9 5l7 7-7 7"));
        }
        items.push(crate::context_menu::entry("folder-reset", &tr!("Reset order"), "M3 12a9 9 0 1 0 3-6.7L3 8M3 3v5h5"));
        crate::context_menu::show(items, crate::context_menu::MenuTarget::Folder(index), x, y);
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reorders_folders_and_keeps_unknown_after() {
        let mk = |id: i32| Folder { id, ..folder() };
        let mut list = vec![mk(1), mk(2), mk(3), mk(4)];
        apply_order(&mut list, &[3, 1]);
        let ids: Vec<i32> = list.iter().map(|f| f.id).collect();
        assert_eq!(ids, vec![3, 1, 2, 4]);
    }

    fn folder() -> Folder {
        Folder {
            id: 2,
            title: "Работа".into(),
            emoticon: None,
            contacts: true,
            non_contacts: false,
            groups: true,
            channels: false,
            bots: false,
            exclude_muted: true,
            exclude_read: false,
            exclude_archived: true,
            include: vec![7],
            exclude: vec![9],
        }
    }

    fn dialog(id: i64, kind: &str) -> DialogRow {
        DialogRow {
            id,
            kind: kind.into(),
            title: String::new(),
            last_text: String::new(),
            last_date: 0,
            last_outgoing: false,
            last_id: 0,
            unread: 0,
            pinned: false,
            archived: false,
            photo_id: None,
            read_outbox: 0,
            read_inbox: 0,
            unread_reactions: 0,
            muted: false,
            contact: false,
            bot: false,
            presence: None,
            can_post: true,
        }
    }

    #[test]
    fn rules_follow_the_webview_build() {
        let f = folder();
        assert!(in_folder(&dialog(1, "group"), &f));
        assert!(!in_folder(&dialog(1, "channel"), &f));
        assert!(!in_folder(&dialog(1, "user"), &f), "not a contact");
        assert!(in_folder(&DialogRow { contact: true, ..dialog(1, "user") }, &f));
        // Listed by hand, whatever the kind or flags
        assert!(in_folder(&DialogRow { muted: true, ..dialog(7, "channel") }, &f));
        // Excluded wins over the kind
        assert!(!in_folder(&dialog(9, "group"), &f));
        assert!(!in_folder(&DialogRow { muted: true, ..dialog(1, "group") }, &f));
        assert!(!in_folder(&DialogRow { archived: true, ..dialog(1, "group") }, &f));
    }
}
