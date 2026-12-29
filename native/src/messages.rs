//! Message actions: reply, edit, copy, pin, forward and delete, plus sending
//! with the reply / edit state shown in the bar above the composer.

use oxigram_core::actions;
use oxigram_core::chats;
use oxigram_core::store::chats::{Entity, MessageRow};
use oxigram_core::{tr, trn};
use slint::{ModelRc, SharedString, VecModel};

use crate::{App, AppWindow, DialogItem, format, run, tg, ui, with_app};

/// What the next sent text does.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum Compose {
    None,
    /// Reply to this message.
    Reply(i32),
    /// Replace the text of this message.
    Edit(i32),
}

pub fn wire(window: &AppWindow) {
    window.on_bar_cancel(cancel_compose);
    window.on_send_text(send_text);
    window.on_schedule_cancel(|| {
        if let Some(ui) = ui() {
            ui.set_schedule_open(false);
        }
    });
    window.on_schedule_preset(|minutes| {
        if let Some(ui) = ui() {
            ui.set_schedule_open(false);
        }
        let ts = if minutes < 0 {
            tomorrow_9am()
        } else {
            chrono::Utc::now().timestamp() + i64::from(minutes) * 60
        };
        send_with_mode(chats::SendMode::ScheduleAt(ts));
    });
    window.on_schedule_custom(|input| {
        let Some(ts) = parse_schedule_time(input.as_str()) else {
            if let Some(ui) = ui() {
                ui.set_schedule_error(tr!("Use HH:MM or YYYY-MM-DD HH:MM").into());
            }
            return;
        };
        if let Some(ui) = ui() {
            ui.set_schedule_open(false);
            ui.set_schedule_error(SharedString::new());
        }
        send_with_mode(chats::SendMode::ScheduleAt(ts));
    });
    window.on_forward_filter(|text| {
        with_app(|app| app.fill_forward(&text.to_lowercase()));
    });
    window.on_forward_pick(forward_pick);
    window.on_reply_to(|id| message_action(id, "reply".into()));
    window.on_composer_link_dismiss(|| {
        with_app(|app| {
            app.link_preview_disabled = true;
            if let Some(ui) = app.ui.upgrade() {
                ui.set_composer_link_off(true);
            }
        });
    });
}

/// Detects the first URL in the composer so the user can disable its link preview.
pub(crate) fn find_first_url(text: &str) -> Option<String> {
    for raw in text.split_whitespace() {
        let trimmed = raw.trim_matches(|c: char| matches!(c, '(' | ')' | '[' | ']' | '<' | '>' | '"' | '\'' | ',' | ';'));
        let lower = trimmed.to_ascii_lowercase();
        let ok = (lower.starts_with("http://") && trimmed.len() > 7)
            || (lower.starts_with("https://") && trimmed.len() > 8)
            || (lower.starts_with("t.me/") && trimmed.len() > 5);
        if ok && trimmed.contains('.') {
            return Some(trimmed.to_owned());
        }
    }
    None
}

pub(crate) fn update_link_preview(text: &str) {
    let url = find_first_url(text).unwrap_or_default();
    with_app(|app| {
        if app.link_preview_url != url {
            app.link_preview_url = url.clone();
            app.link_preview_disabled = false;
        }
        if let Some(ui) = app.ui.upgrade() {
            ui.set_composer_link_url(url.into());
            ui.set_composer_link_off(app.link_preview_disabled);
        }
    });
}

pub(crate) fn clear_link_preview(ui: Option<&AppWindow>) {
    with_app(|app| {
        app.link_preview_url.clear();
        app.link_preview_disabled = false;
    });
    if let Some(ui) = ui {
        ui.set_composer_link_url(SharedString::new());
        ui.set_composer_link_off(false);
    }
}

/// A locally queued text message that failed to send, kept so the user can
/// retry or discard it from its context menu without overwriting a new draft.
#[derive(Clone)]
pub(crate) struct FailedSend {
    pub peer: i64,
    pub text: String,
    pub reply_to: Option<i32>,
    pub mode: chats::SendMode,
}

pub(crate) fn message_action(id: i32, name: SharedString) {
    if id < 0 {
        match name.as_str() {
            "retry" => {
                let entry = with_app(|app| {
                    let item = app.failed_sends.remove(&id)?;
                    app.remove_ids(&[id]);
                    Some(item)
                })
                .flatten();
                if let Some(item) = entry {
                    send_text_with_options(item.peer, item.text, item.reply_to, item.mode, true);
                }
            }
            "discard" => {
                with_app(|app| {
                    app.failed_sends.remove(&id);
                    app.remove_ids(&[id]);
                });
            }
            _ => {}
        }
        return;
    }
    let Some(Some(row)) = with_app(|app| app.messages.iter().find(|m| m.id == id).cloned()) else {
        return;
    };
    match name.as_str() {
        "reply" => start_reply(&row),
        "copy" => {
            if row.noforwards {
                crate::menus::toast(tr!("Copying is forbidden in this chat"));
                return;
            }
            if let Some(ui) = ui() {
                ui.invoke_copy_text(row.text.as_str().into());
            }
            crate::menus::toast(tr!("Text copied"));
        }
        // Makes this one bubble selectable (see MessageView in app.slint).
        "select" => {
            if row.noforwards {
                crate::menus::toast(tr!("Copying is forbidden in this chat"));
                return;
            }
            if let Some(ui) = ui() {
                ui.set_selecting_id(row.id);
            }
        }
        "edit" => start_edit(&row),
        "pin" => {
            let peer = row.peer_id;
            run(
                async move { actions::pin_message(tg(), peer, id, true).await },
                move |done| match done {
                    Ok(()) => {
                        crate::menus::toast(tr!("Message pinned"));
                        if with_app(|app| app.chat == Some(peer)).unwrap_or(false) {
                            crate::pinned::load(peer);
                        }
                    }
                    Err(err) => crate::menus::toast(&format::error(&err)),
                },
            );
        }
        "copy-msg-link" => {
            let peer = row.peer_id;
            run(
                async move { actions::message_link(tg(), peer, id).await },
                |done| match done {
                    Ok(link) => {
                        if let Some(ui) = ui() {
                            ui.invoke_copy_text(link.into());
                        }
                        crate::menus::toast(tr!("Link copied"));
                    }
                    Err(err) => crate::menus::toast(&format::error(&err)),
                },
            );
        }
        // An album goes as a whole.
        "forward" => {
            if row.noforwards {
                crate::menus::toast(tr!("Forwarding is forbidden in this chat"));
                return;
            }
            let ids = with_app(|app| app.with_albums(&[id])).unwrap_or_default();
            open_forward(ids);
        }
        "delete" => {
            let ids = with_app(|app| app.with_albums(&[row.id])).unwrap_or_default();
            ask_delete(ids, false);
        }
        _ => {}
    }
}

fn first_line(row: &MessageRow) -> String {
    match row.text.lines().find(|l| !l.trim().is_empty()) {
        Some(line) => line.to_owned(),
        None => format::kind_label(&row.kind).unwrap_or_default().to_owned(),
    }
}

fn set_bar(ui: &AppWindow, mode: &str, title: &str, text: &str) {
    ui.set_bar_mode(mode.into());
    ui.set_bar_title(title.into());
    ui.set_bar_text(text.into());
}

fn start_reply(row: &MessageRow) {
    with_app(|app| {
        app.compose = Compose::Reply(row.id);
        let who = if row.outgoing {
            tr!("You")
        } else if row.sender_name.is_empty() {
            app.chat
                .and_then(|peer| app.dialog(peer))
                .map(format::dialog_title)
                .unwrap_or_default()
        } else {
            row.sender_name.clone()
        };
        if let Some(ui) = app.ui.upgrade() {
            set_bar(&ui, "reply", &tr!("Reply to {}", who), &first_line(row));
            ui.invoke_focus_composer();
        }
    });
}

pub(crate) fn start_edit(row: &MessageRow) {
    if !(row.outgoing && row.kind == "text") {
        return;
    }
    with_app(|app| {
        app.compose = Compose::Edit(row.id);
        if let Some(ui) = app.ui.upgrade() {
            set_bar(&ui, "edit", &tr!("Editing"), &first_line(row));
            ui.invoke_set_composer(to_markup(&row.text, &row.entities).into());
            ui.invoke_focus_composer();
        }
    });
}

/// The bar's cross. The composer has no getter for the text typed before an
/// edit began, so cancelling an edit clears it instead of restoring a draft.
fn cancel_compose() {
    with_app(|app| {
        let was_edit = matches!(app.compose, Compose::Edit(_));
        app.compose = Compose::None;
        if let Some(ui) = app.ui.upgrade() {
            ui.set_bar_mode(SharedString::new());
            if was_edit {
                // The draft from before the edit comes back.
                ui.invoke_set_composer(app.chat.map(crate::drafts::get).unwrap_or_default().into());
            }
        }
    });
}

/// Opens the forward picker for these messages.
pub(crate) fn open_forward(ids: Vec<i32>) {
    with_app(|app| {
        app.forward_ids = ids;
        app.fill_forward("");
        if let Some(ui) = app.ui.upgrade() {
            ui.set_forward_open(true);
        }
    });
}

/// Asks, then deletes these messages (one bubble, an album or a selection).
/// `selection`: leave selection mode once done.
pub(crate) fn ask_delete(ids: Vec<i32>, selection: bool) {
    let Some(Some((peer, kind, all_own, bubbles))) = with_app(|app| {
        let peer = app.chat?;
        let all_own = ids.iter().all(|id| app.messages.iter().find(|m| m.id == *id).is_some_and(|m| m.outgoing));
        let bubbles = if selection { app.selected.len() } else { 1 };
        Some((peer, app.chat_kind().to_owned(), all_own, bubbles))
    }) else {
        return;
    };
    let big = peer <= -1_000_000_000_000;
    let check = if !big && all_own && kind != "saved" {
        if kind == "user" { tr!("Also delete for the other person") } else { tr!("Also delete for everyone") }
    } else {
        String::new()
    };
    let has_check = !check.is_empty();
    let title = if bubbles > 1 {
        trn!("Delete {n} message?", "Delete {n} messages?", bubbles)
    } else {
        tr!("Delete message?")
    };
    crate::menus::confirm(
        &title,
        &tr!("This action cannot be undone."),
        &tr!("Delete"),
        &check,
        move |checked| {
            let for_everyone = big || (has_check && checked);
            // Gone from the chat at once, as in the official apps: the request
            // can take a while (a connection that slept reconnects first).
            with_app(|app| {
                for id in &ids {
                    app.remove_message(peer, *id);
                }
                if selection {
                    app.clear_selection();
                }
            });
            run(
                async move { actions::delete_messages(tg(), peer, &ids, for_everyone).await },
                move |done| {
                    if let Err(err) = done {
                        crate::menus::toast(tr!("Could not delete: {}", format::error(&err)));
                        // Bring the messages back by reloading the chat.
                        if with_app(|app| app.chat == Some(peer)).unwrap_or(false) {
                            crate::open_chat(peer);
                        }
                    }
                },
            );
        },
    );
}

fn forward_pick(index: i32) {
    let Some(Some((from, to, ids))) = with_app(|app| {
        let to = app.forward_shown.get(usize::try_from(index).ok()?).copied()?;
        if let Some(ui) = app.ui.upgrade() {
            ui.set_forward_open(false);
        }
        Some((app.chat?, to, std::mem::take(&mut app.forward_ids)))
    }) else {
        return;
    };
    run(
        async move { actions::forward(tg(), from, &ids, to).await },
        move |done| match done {
            Ok(rows) => {
                // Forwarding into the open chat shows the copies at once.
                with_app(|app| {
                    for row in rows {
                        app.add_message(row);
                    }
                });
                crate::menus::toast(tr!("Forwarded"));
            }
            Err(err) => crate::menus::toast(&format::error(&err)),
        },
    );
}

pub(crate) fn send_menu_action(action: &str) {
    match action {
        "send-silent" => send_with_mode(chats::SendMode::Silent),
        "send-online" => send_with_mode(chats::SendMode::WhenOnline),
        "send-schedule" => {
            if let Some(ui) = ui() {
                ui.set_schedule_error(SharedString::new());
                ui.set_schedule_open(true);
            }
        }
        _ => {}
    }
}

fn tomorrow_9am() -> i64 {
    use chrono::{Duration, Local, NaiveTime, TimeZone};
    let tomorrow = Local::now().date_naive() + Duration::days(1);
    let dt = tomorrow.and_time(NaiveTime::from_hms_opt(9, 0, 0).unwrap());
    Local
        .from_local_datetime(&dt)
        .earliest()
        .map_or_else(|| chrono::Utc::now().timestamp() + 12 * 3600, |d| d.timestamp())
}

/// Parses `"HH:MM"` (today if still in the future, otherwise tomorrow) or `"YYYY-MM-DD HH:MM"`.
pub fn parse_schedule_time(input: &str) -> Option<i64> {
    use chrono::{Duration, Local, NaiveDateTime, NaiveTime, TimeZone};
    let trimmed = input.trim();
    let now = Local::now();
    if let Ok(naive) = NaiveDateTime::parse_from_str(trimmed, "%Y-%m-%d %H:%M") {
        let dt = Local.from_local_datetime(&naive).earliest()?;
        return (dt.timestamp() > now.timestamp() + 15).then_some(dt.timestamp());
    }
    if let Ok(time) = NaiveTime::parse_from_str(trimmed, "%H:%M") {
        let mut date = now.date_naive();
        let mut dt = Local.from_local_datetime(&date.and_time(time)).earliest()?;
        if dt.timestamp() <= now.timestamp() + 15 {
            date += Duration::days(1);
            dt = Local.from_local_datetime(&date.and_time(time)).earliest()?;
        }
        return Some(dt.timestamp());
    }
    None
}

pub(crate) fn send_text(text: SharedString) {
    send_text_with_mode(text, chats::SendMode::Normal);
}

fn send_with_mode(mode: chats::SendMode) {
    let Some(text) = ui().map(|u| u.get_composer_text()) else { return };
    send_text_with_mode(text, mode);
}

fn send_text_with_mode(text: SharedString, mode: chats::SendMode) {
    let text = text.to_string();
    if text.trim().is_empty() {
        return;
    }
    let Some(Some((peer, compose, thread, link_preview))) = with_app(|app| {
        app.chat.map(|peer| (peer, app.compose, app.thread, !app.link_preview_disabled))
    }) else {
        return;
    };
    if let Some(ui) = ui() {
        // After an edit the draft from before it comes back.
        let rest = if matches!(compose, Compose::Edit(_)) { crate::drafts::get(peer) } else { String::new() };
        ui.invoke_set_composer(rest.into());
        ui.set_chat_error(SharedString::new());
        ui.set_bar_mode(SharedString::new());
        ui.invoke_scroll_to_bottom();
        ui.set_composer_link_url(SharedString::new());
        ui.set_composer_link_off(false);
    }
    with_app(|app| {
        app.compose = Compose::None;
        app.link_preview_url.clear();
        app.link_preview_disabled = false;
    });
    let draft = text.clone();
    let failed_edit = move |app: &mut App, err: &oxigram_core::error::UiError| {
        app.chat_error(err);
        if app.chat == Some(peer) {
            if let Some(ui) = app.ui.upgrade()
                && ui.get_composer_text().trim().is_empty()
            {
                ui.invoke_set_composer(draft.clone().into());
            }
        } else {
            // Another chat is open now: the text goes back to its own draft.
            crate::drafts::set(peer, &draft);
        }
    };
    match compose {
        Compose::Edit(id) => {
            let edited = text.trim().to_owned();
            run(
                async move { actions::edit_message(tg(), peer, id, &text).await },
                move |done| {
                    with_app(|app| match done {
                        Ok(()) => app.set_edited(peer, id, edited),
                        Err(err) => failed_edit(app, &err),
                    });
                },
            );
        }
        Compose::Reply(_) | Compose::None => {
            let reply_to = match compose {
                Compose::Reply(id) => Some(id),
                _ => thread,
            };
            send_text_with_options(peer, text, reply_to, mode, link_preview);
        }
    }
}

fn send_text_with_options(
    peer: i64,
    text: String,
    reply_to: Option<i32>,
    mode: chats::SendMode,
    link_preview: bool,
) {
    let draft = text.clone();
    run(
        async move { chats::send_message_with_preview(tg(), peer, &text, reply_to, mode, link_preview).await },
        move |sent| {
            with_app(|app| match sent {
                Ok(Some(row)) => {
                    app.add_message(row);
                    if mode == chats::SendMode::Silent {
                        crate::menus::toast(tr!("Sent silently"));
                    }
                }
                Ok(None) => {
                    let note = match mode {
                        chats::SendMode::WhenOnline => tr!("Will send when online"),
                        _ => tr!("Message scheduled"),
                    };
                    crate::menus::toast(note);
                }
                Err(err) => {
                    app.chat_error(&err);
                    if app.chat == Some(peer) {
                        let id = app.next_failed_id;
                        app.next_failed_id -= 1;
                        let now = std::time::SystemTime::now()
                            .duration_since(std::time::UNIX_EPOCH)
                            .map_or(0, |d| d.as_secs() as i64);
                        app.failed_sends.insert(
                            id,
                            FailedSend {
                                peer,
                                text: draft.clone(),
                                reply_to,
                                mode,
                            },
                        );
                        app.add_message(oxigram_core::store::chats::MessageRow {
                            id,
                            peer_id: peer,
                            sender_id: None,
                            sender_name: String::new(),
                            sender_photo: None,
                            date: now,
                            text: draft,
                            kind: "text".into(),
                            outgoing: true,
                            edited: false,
                            image_w: 0,
                            image_h: 0,
                            file_name: String::new(),
                            file_size: 0,
                            playable: false,
                            duration: 0,
                            waveform: Vec::new(),
                            track: String::new(),
                            buttons: Vec::new(),
                            forwarded_from: String::new(),
                            forwarded_from_id: None,
                            noforwards: false,
                            grouped_id: None,
                            reactions: Vec::new(),
                            reply_to_id: reply_to,
                            comments: 0,
                            entities: Vec::new(),
                            web: None,
                        });
                    } else {
                        crate::drafts::set(peer, &draft);
                    }
                }
            });
        },
    );
}

impl App {
    /// Fills the forward picker: active chats first, then the archive, narrowed
    /// by `needle` (lowercase part of a title).
    pub(crate) fn fill_forward(&mut self, needle: &str) {
        let rows: Vec<&oxigram_core::store::chats::DialogRow> = self
            .dialogs
            .iter()
            .filter(|d| !d.archived)
            .chain(self.dialogs.iter().filter(|d| d.archived))
            .filter(|d| needle.is_empty() || format::dialog_title(d).to_lowercase().contains(needle))
            .collect();
        let shown: Vec<i64> = rows.iter().map(|d| d.id).collect();
        let items: Vec<DialogItem> = rows.into_iter().map(|d| self.dialog_item(d)).collect();
        self.forward_shown = shown;
        if let Some(ui) = self.ui.upgrade() {
            ui.set_forward_items(ModelRc::from(std::rc::Rc::new(VecModel::from(items))));
        }
    }

    /// Takes a message out of the open chat, like a live `Deleted` event.
    fn remove_message(&mut self, peer: i64, id: i32) {
        if self.chat != Some(peer) {
            return;
        }
        if self.compose == Compose::Reply(id) || self.compose == Compose::Edit(id) {
            let was_edit = matches!(self.compose, Compose::Edit(_));
            self.compose = Compose::None;
            if let Some(ui) = self.ui.upgrade() {
                ui.set_bar_mode(SharedString::new());
                if was_edit {
                    ui.invoke_set_composer(crate::drafts::get(peer).into());
                }
            }
        }
        self.remove_ids(&[id]);
    }

    /// Shows the text of an edit that Telegram accepted; the live `Edited`
    /// update that follows brings the real formatting.
    fn set_edited(&mut self, peer: i64, id: i32, text: String) {
        if self.chat != Some(peer) {
            return;
        }
        if let Some(index) = self.messages.iter().position(|m| m.id == id) {
            let m = &mut self.messages[index];
            m.text = text;
            m.edited = true;
            self.refresh_row(index);
        }
    }
}

/// Inverse of the formatting parser: puts the markup marks back around the
/// formatted spans so an edit keeps them. Entity offsets count UTF-16 units.
pub(crate) fn to_markup(text: &str, entities: &[Entity]) -> String {
    // Byte index of every UTF-16 unit; units inside a char map to its end.
    let mut at_unit: Vec<usize> = Vec::with_capacity(text.len() + 1);
    for (byte, ch) in text.char_indices() {
        at_unit.push(byte);
        if ch.len_utf16() == 2 {
            at_unit.push(byte + ch.len_utf8());
        }
    }
    at_unit.push(text.len());
    let byte_at = |unit: i32| at_unit[usize::try_from(unit).unwrap_or(0).min(at_unit.len() - 1)];

    let mut inserts: Vec<(usize, String, u8)> = Vec::new();
    for e in entities {
        let start = byte_at(e.offset);
        let end = byte_at(e.offset.saturating_add(e.length));
        if start >= end {
            continue;
        }
        // Ordering at the same byte offset (sorted back-to-front, so higher rank
        // is inserted earlier and ends up further to the right):
        //   0 = closing mark, 1 = quote prefix (`> ` / `>> `), 2 = opening mark.
        match e.kind.as_str() {
            "bold" => {
                inserts.push((start, "**".into(), 2));
                inserts.push((end, "**".into(), 0));
            }
            "italic" => {
                inserts.push((start, "__".into(), 2));
                inserts.push((end, "__".into(), 0));
            }
            "underline" => {
                inserts.push((start, "<u>".into(), 2));
                inserts.push((end, "</u>".into(), 0));
            }
            "strike" => {
                inserts.push((start, "~~".into(), 2));
                inserts.push((end, "~~".into(), 0));
            }
            "spoiler" => {
                inserts.push((start, "||".into(), 2));
                inserts.push((end, "||".into(), 0));
            }
            "code" => {
                inserts.push((start, "`".into(), 2));
                inserts.push((end, "`".into(), 0));
            }
            "pre" => {
                let open = match e.target.as_deref().filter(|l| !l.trim().is_empty()) {
                    Some(lang) => format!("```{}\n", lang.trim()),
                    None => "```".to_owned(),
                };
                inserts.push((start, open, 2));
                inserts.push((end, "```".into(), 0));
            }
            "textUrl" => {
                if let Some(url) = e.target.as_deref().filter(|u| !u.trim().is_empty()) {
                    inserts.push((start, "[".into(), 2));
                    inserts.push((end, format!("]({})", url.trim()), 0));
                }
            }
            "quote" | "collapsedQuote" => {
                let prefix = if e.kind == "collapsedQuote" { ">> " } else { "> " };
                let mut pos = start;
                while pos < end {
                    inserts.push((pos, prefix.into(), 1));
                    match text[pos..end].find('\n') {
                        Some(rel) => pos += rel + 1,
                        None => break,
                    }
                }
            }
            _ => {}
        }
    }
    // Back to front, so earlier positions stay valid; at one position,
    // opening marks (2) are applied first, then quote prefixes (1), then closing marks (0).
    inserts.sort_by(|a, b| b.0.cmp(&a.0).then(b.2.cmp(&a.2)));
    let mut out = text.to_owned();
    for (at, mark, _) in inserts {
        out.insert_str(at, &mark);
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_custom_schedule_time() {
        assert!(parse_schedule_time("2099-01-01 12:30").is_some());
        assert!(parse_schedule_time("23:59").is_some());
        assert!(parse_schedule_time("2000-01-01 12:00").is_none());
        assert!(parse_schedule_time("invalid").is_none());
    }

    fn entity(kind: &str, offset: i32, length: i32) -> Entity {
        Entity { kind: kind.into(), offset, length, target: None }
    }

    #[test]
    fn marks_cyrillic_span() {
        assert_eq!(to_markup("привет мир", &[entity("bold", 0, 6)]), "**привет** мир");
    }

    #[test]
    fn offsets_are_utf16_after_an_emoji() {
        // The emoji is two UTF-16 units but four bytes.
        assert_eq!(to_markup("😀 мир", &[entity("italic", 3, 3)]), "😀 __мир__");
    }

    #[test]
    fn nested_and_adjacent_spans() {
        let e = [entity("bold", 0, 3), entity("code", 0, 3), entity("strike", 3, 2)];
        assert_eq!(to_markup("abcde", &e), "`**abc`**~~de~~");
    }

    #[test]
    fn unknown_kinds_and_overflow_are_safe() {
        assert_eq!(to_markup("abc", &[entity("url", 0, 3)]), "abc");
        assert_eq!(to_markup("abc", &[entity("bold", 1, 50)]), "a**bc**");
    }

    #[test]
    fn keeps_underline_quotes_links_and_pre_language() {
        let q = [entity("quote", 0, 5), entity("underline", 0, 5)];
        assert_eq!(to_markup("hello", &q), "> <u>hello</u>");
        let cq = [entity("collapsedQuote", 0, 5)];
        assert_eq!(to_markup("a\nb\nc", &cq), ">> a\n>> b\n>> c");
        let link = [Entity {
            kind: "textUrl".into(),
            offset: 4,
            length: 4,
            target: Some("https://example.com".into()),
        }];
        assert_eq!(to_markup("see here now", &link), "see [here](https://example.com) now");
        let pre = [Entity {
            kind: "pre".into(),
            offset: 0,
            length: 12,
            target: Some("rust".into()),
        }];
        assert_eq!(to_markup("fn main() {}", &pre), "```rust\nfn main() {}```");
    }
}
