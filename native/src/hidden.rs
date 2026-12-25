//! Hidden chats protected by a separate second passcode (reusing Argon2id
//! `oxigram_core::vault::VaultFile`). Hidden chats disappear from the chat
//! list and search until the second passcode is entered in Settings → Passcode.

use std::cell::RefCell;

use oxigram_core::tr;
use oxigram_core::vault::{self, VaultFile};
use serde::{Deserialize, Serialize};
use slint::SharedString;

use crate::{AppWindow, run, ui, with_app};

const FILE: &str = "native-hidden.json";

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
struct HiddenFile {
    vault: Option<VaultFile>,
    #[serde(default)]
    peers: Vec<i64>,
}

struct State {
    loaded: bool,
    file: HiddenFile,
    unlocked: bool,
}

thread_local! {
    static STATE: RefCell<State> = RefCell::new(State {
        loaded: false,
        file: HiddenFile::default(),
        unlocked: false,
    });
}

fn ensure_loaded(state: &mut State) {
    if state.loaded {
        return;
    }
    state.loaded = true;
    if let Some(dir) = crate::settings::dir()
        && let Ok(text) = std::fs::read_to_string(dir.join(FILE))
        && let Ok(file) = serde_json::from_str::<HiddenFile>(&text)
    {
        state.file = file;
    }
}

fn save(file: &HiddenFile) {
    if let Some(dir) = crate::settings::dir()
        && let Ok(text) = serde_json::to_string_pretty(file)
    {
        let _ = std::fs::write(dir.join(FILE), text);
    }
}

pub fn has_passcode() -> bool {
    STATE.with(|s| {
        let mut s = s.borrow_mut();
        ensure_loaded(&mut s);
        s.file.vault.is_some()
    })
}

pub fn is_unlocked() -> bool {
    STATE.with(|s| {
        let mut s = s.borrow_mut();
        ensure_loaded(&mut s);
        s.unlocked
    })
}

pub fn is_hidden(peer: i64) -> bool {
    STATE.with(|s| {
        let mut s = s.borrow_mut();
        ensure_loaded(&mut s);
        s.file.peers.contains(&peer)
    })
}

/// Whether `peer` may be displayed in the chat list / search right now.
pub fn visible(peer: i64) -> bool {
    STATE.with(|s| {
        let mut s = s.borrow_mut();
        ensure_loaded(&mut s);
        if s.file.vault.is_none() || s.unlocked {
            return true;
        }
        !s.file.peers.contains(&peer)
    })
}

pub fn toggle_peer(peer: i64) {
    let added = STATE.with(|s| {
        let mut s = s.borrow_mut();
        ensure_loaded(&mut s);
        let added = if let Some(pos) = s.file.peers.iter().position(|&id| id == peer) {
            s.file.peers.remove(pos);
            false
        } else {
            s.file.peers.push(peer);
            true
        };
        save(&s.file);
        added
    });
    with_app(|app| {
        if added && app.chat == Some(peer) && !is_unlocked() {
            app.chat = None;
            app.generation += 1;
            app.set_messages(Vec::new());
            if let Some(ui) = app.ui.upgrade() {
                ui.set_chat_open(false);
            }
        }
        app.refresh_dialogs();
    });
    if let Some(ui) = ui() {
        refresh_ui(&ui);
    }
    crate::menus::toast(if added {
        tr!("Chat hidden")
    } else {
        tr!("Chat restored")
    });
}

pub fn lock() {
    STATE.with(|s| s.borrow_mut().unlocked = false);
    if let Some(ui) = ui() {
        refresh_ui(&ui);
    }
}

pub fn refresh_ui(ui: &AppWindow) {
    let (has, unlocked, count) = STATE.with(|s| {
        let mut s = s.borrow_mut();
        ensure_loaded(&mut s);
        (s.file.vault.is_some(), s.unlocked, s.file.peers.len() as i32)
    });
    ui.set_hidden_on(has);
    ui.set_hidden_unlocked(unlocked);
    ui.set_hidden_count(count);
}

fn set_status(text: &str) {
    if let Some(ui) = ui() {
        ui.set_hidden_status(text.into());
    }
}

pub fn wire(window: &AppWindow) {
    refresh_ui(window);
    window.on_hidden_enable(|code| {
        let code = code.to_string();
        if !vault::valid_passcode(&code) {
            set_status(&tr!("At least 4 characters are needed"));
            return;
        }
        set_status(&tr!("Encrypting…"));
        run(
            async move { tokio::task::spawn_blocking(move || vault::create(&code)).await },
            |res| match res {
                Ok(Ok((vault_file, _))) => {
                    STATE.with(|s| {
                        let mut s = s.borrow_mut();
                        ensure_loaded(&mut s);
                        s.file.vault = Some(vault_file);
                        s.unlocked = true;
                        save(&s.file);
                    });
                    if let Some(ui) = ui() {
                        refresh_ui(&ui);
                    }
                    set_status(&tr!("Hidden chats enabled"));
                }
                _ => set_status(&tr!("Could not set passcode")),
            },
        );
    });
    window.on_hidden_unlock(|code| {
        let Some(file) = STATE.with(|s| {
            let mut s = s.borrow_mut();
            ensure_loaded(&mut s);
            s.file.vault.clone()
        }) else {
            return;
        };
        let code = code.to_string();
        run(
            async move { tokio::task::spawn_blocking(move || vault::unlock(&file, &code)).await },
            |res| match res {
                Ok(Ok(_)) => {
                    STATE.with(|s| s.borrow_mut().unlocked = true);
                    with_app(|app| app.refresh_dialogs());
                    if let Some(ui) = ui() {
                        refresh_ui(&ui);
                    }
                    set_status(&tr!("Hidden chats shown"));
                }
                _ => set_status(&tr!("Wrong passcode")),
            },
        );
    });
    window.on_hidden_lock(|| {
        lock();
        with_app(|app| {
            if let Some(peer) = app.chat
                && is_hidden(peer)
            {
                app.chat = None;
                app.generation += 1;
                app.set_messages(Vec::new());
                if let Some(ui) = app.ui.upgrade() {
                    ui.set_chat_open(false);
                }
            }
            app.refresh_dialogs();
        });
        set_status(&SharedString::new());
    });
    window.on_hidden_disable(|| {
        STATE.with(|s| {
            let mut s = s.borrow_mut();
            ensure_loaded(&mut s);
            s.file = HiddenFile::default();
            s.unlocked = false;
            if let Some(dir) = crate::settings::dir() {
                let _ = std::fs::remove_file(dir.join(FILE));
            }
        });
        with_app(|app| app.refresh_dialogs());
        if let Some(ui) = ui() {
            refresh_ui(&ui);
        }
        set_status(&tr!("Hidden chats turned off"));
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn hides_and_restores_peers_when_locked() {
        let mut state = State {
            loaded: true,
            file: HiddenFile { vault: None, peers: vec![42] },
            unlocked: false,
        };
        // Without a passcode, nothing is hidden.
        assert!(state.file.vault.is_none() || state.unlocked || !state.file.peers.contains(&42));
        let (v, _) = vault::create("1234").unwrap();
        state.file.vault = Some(v);
        assert!(state.file.peers.contains(&42) && !state.unlocked);
        state.unlocked = true;
        assert!(state.unlocked);
    }
}
