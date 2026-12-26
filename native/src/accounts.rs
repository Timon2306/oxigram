//! Several accounts, one at a time. Each account is a profile of its own
//! (session, database, passcode, drafts); switching restarts Oxigram with
//! the other one. The first account keeps the usual folders, the others live
//! in `accounts/<id>` inside them. `accounts.json` in the first account's
//! config folder says which is which.

use std::cell::RefCell;
use std::path::{Path, PathBuf};

use oxigram_core::tr;
use serde::{Deserialize, Serialize};
use slint::{ModelRc, VecModel};

use crate::{AccountItem, AppWindow, run, tg, ui};

const FILE: &str = "accounts.json";
const SUBDIR: &str = "accounts";
const SETTINGS: &str = "native-settings.json";

#[derive(Serialize, Deserialize, Clone, Debug, Default, PartialEq)]
struct Account {
    id: u32,
    /// Empty until the account has signed in once.
    name: String,
}

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
#[serde(default)]
struct Registry {
    active: u32,
    /// Ids are never reused.
    next: u32,
    list: Vec<Account>,
    /// Folders to delete at the next start, when nothing holds them open.
    removed: Vec<u32>,
}

impl Default for Registry {
    fn default() -> Self {
        Self { active: 0, next: 1, list: vec![Account::default()], removed: Vec::new() }
    }
}

impl Registry {
    fn load(base: &Path) -> Self {
        let mut registry: Self = std::fs::read(base.join(FILE))
            .ok()
            .and_then(|raw| serde_json::from_slice(&raw).ok())
            .unwrap_or_default();
        if !registry.list.iter().any(|a| a.id == 0) {
            registry.list.insert(0, Account::default());
        }
        if !registry.list.iter().any(|a| a.id == registry.active) {
            registry.active = 0;
        }
        registry
    }

    fn save(&self, base: &Path) -> std::io::Result<()> {
        std::fs::create_dir_all(base)?;
        let raw = serde_json::to_vec_pretty(self).map_err(std::io::Error::other)?;
        let partial = base.join(format!("{FILE}.tmp"));
        std::fs::write(&partial, raw)?;
        std::fs::rename(partial, base.join(FILE))
    }

    fn add(&mut self) -> u32 {
        let id = self.next;
        self.next += 1;
        self.list.push(Account { id, name: String::new() });
        id
    }

    /// Moves to `target`. An account left signed out is dropped from the list
    /// (the first one only loses its name: its folders are the app's own).
    fn switch(&mut self, target: u32, signed_out: bool) {
        let left = self.active;
        self.active = target;
        if !signed_out || left == target {
            return;
        }
        if left == 0 {
            if let Some(first) = self.list.iter_mut().find(|a| a.id == 0) {
                first.name.clear();
            }
        } else {
            self.list.retain(|a| a.id != left);
            self.removed.push(left);
        }
    }
}

/// The three folders of one profile.
#[derive(Clone)]
pub struct Dirs {
    pub config: PathBuf,
    pub data: PathBuf,
    pub cache: PathBuf,
}

impl Dirs {
    fn of(&self, id: u32) -> Dirs {
        if id == 0 {
            return self.clone();
        }
        let sub = |dir: &Path| dir.join(SUBDIR).join(id.to_string());
        Dirs { config: sub(&self.config), data: sub(&self.data), cache: sub(&self.cache) }
    }
}

struct State {
    /// The first account's folders.
    base: Dirs,
    registry: Registry,
}

thread_local! {
    static STATE: RefCell<Option<State>> = const { RefCell::new(None) };
}

fn state<R>(f: impl FnOnce(&mut State) -> R) -> Option<R> {
    STATE.with(|s| s.borrow_mut().as_mut().map(f))
}

/// Reads the registry, deletes the folders of dropped accounts and returns
/// the active account's folders. Call once, after the single-copy claim.
pub fn init(base: Dirs) -> Dirs {
    let mut registry = Registry::load(&base.config);
    if !registry.removed.is_empty() {
        for id in std::mem::take(&mut registry.removed) {
            if id == 0 {
                continue;
            }
            let gone = base.of(id);
            for dir in [gone.config, gone.data, gone.cache] {
                let _ = std::fs::remove_dir_all(dir);
            }
        }
        let _ = registry.save(&base.config);
    }
    let active = base.of(registry.active);
    STATE.with(|s| *s.borrow_mut() = Some(State { base, registry }));
    active
}

pub fn wire(window: &AppWindow) {
    window.on_switch_account(|id| switch(id.max(0) as u32));
    window.on_add_account(add);
    show(window);
}

/// Puts the list on screen.
pub fn show(window: &AppWindow) {
    let items = state(|s| {
        s.registry
            .list
            .iter()
            .enumerate()
            .map(|(at, account)| AccountItem {
                id: account.id as i32,
                name: if account.name.is_empty() {
                    tr!("Account {}", at + 1).into()
                } else {
                    account.name.as_str().into()
                },
                active: account.id == s.registry.active,
            })
            .collect::<Vec<_>>()
    })
    .unwrap_or_default();
    window.set_accounts(ModelRc::new(VecModel::from(items)));
}

/// Remembers the signed-in account's name for the list.
pub fn remember(name: &str) {
    state(|s| {
        let active = s.registry.active;
        if let Some(account) = s.registry.list.iter_mut().find(|a| a.id == active)
            && account.name != name
        {
            account.name = name.to_owned();
            let _ = s.registry.save(&s.base.config);
        }
    });
    if let Some(window) = ui() {
        show(&window);
    }
}

fn add() {
    let Some(Some((id, dirs))) = state(|s| {
        let mut registry = s.registry.clone();
        let id = registry.add();
        registry.save(&s.base.config).ok()?;
        s.registry = registry;
        Some((id, s.base.of(id)))
    }) else {
        return;
    };
    // The API keys and the proxy go along, so only the sign-in is left.
    run(async move { tg().seed_profile(&dirs.config).await }, move |_| switch(id));
}

fn switch(target: u32) {
    let Some(window) = ui() else { return };
    let stage = window.get_stage();
    let signed_out = ["keys", "phone", "code", "qr", "password"].contains(&stage.as_str());
    crate::drafts::save_now();
    let switched = state(|s| {
        if target == s.registry.active || !s.registry.list.iter().any(|a| a.id == target) {
            return false;
        }
        let from = s.base.of(s.registry.active).config;
        let to = s.base.of(target).config;
        let mut registry = s.registry.clone();
        registry.switch(target, signed_out);
        if registry.save(&s.base.config).is_err() {
            return false;
        }
        s.registry = registry;
        // Settings are the app's, not the account's: they move along.
        let _ = std::fs::create_dir_all(&to);
        let _ = std::fs::copy(from.join(SETTINGS), to.join(SETTINGS));
        true
    });
    if switched == Some(true) {
        restart();
    }
}

fn restart() {
    // Readable copies of videos must not outlive a passcode account's run.
    if tg().passcode_on() {
        let _ = std::fs::remove_dir_all(tg().cache_dir.join("files"));
    }
    // An AppImage's own exe disappears with its mount.
    let exe = std::env::var_os("APPIMAGE").map(PathBuf::from).or_else(|| std::env::current_exe().ok());
    let Some(exe) = exe else { return };
    crate::single::release();
    // If the start fails, the choice is saved and applies at the next one.
    let _ = std::process::Command::new(exe).spawn();
    let _ = slint::quit_event_loop();
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ids(registry: &Registry) -> Vec<u32> {
        registry.list.iter().map(|a| a.id).collect()
    }

    #[test]
    fn no_limit_and_ids_are_not_reused() {
        let mut registry = Registry::default();
        for _ in 0..10 {
            registry.add();
        }
        assert_eq!(registry.list.len(), 11);
        registry.switch(10, false);
        registry.switch(0, true);
        assert_eq!(registry.removed, vec![10]);
        assert_eq!(registry.add(), 11);
    }

    #[test]
    fn leaving_signed_out_drops_only_extra_accounts() {
        let mut registry = Registry::default();
        registry.list[0].name = "First".into();
        let id = registry.add();
        registry.switch(id, true);
        assert_eq!(ids(&registry), vec![0, id]);
        assert!(registry.list[0].name.is_empty());
        registry.switch(0, false);
        assert_eq!(ids(&registry), vec![0, id]);
    }

    #[test]
    fn init_deletes_dropped_folders_only() {
        let root = std::env::temp_dir().join(format!("oxigram-accounts-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        let base = Dirs { config: root.join("config"), data: root.join("data"), cache: root.join("cache") };
        for id in [1, 2] {
            std::fs::create_dir_all(base.of(id).data).unwrap();
        }
        let mut registry = Registry::default();
        registry.add();
        registry.add();
        registry.switch(1, false);
        registry.switch(2, true);
        registry.save(&base.config).unwrap();

        let active = init(base.clone());
        assert_eq!(active.data, base.of(2).data);
        assert!(!base.of(1).data.exists());
        assert!(base.of(2).data.exists());

        // An unreadable list deletes nothing.
        std::fs::write(base.config.join(FILE), "broken").unwrap();
        assert_eq!(init(base.clone()).data, base.data);
        assert!(base.of(2).data.exists());
        let _ = std::fs::remove_dir_all(&root);
    }
}
