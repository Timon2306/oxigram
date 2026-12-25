//! Lightweight Poll viewer and voting modal.

use std::cell::RefCell;

use oxigram_core::chats::{self, PollView};
use oxigram_core::tr;
use slint::{ModelRc, SharedString, VecModel};

use crate::{AppWindow, PollOptionItem, format, run, tg, ui};

struct ActivePoll {
    peer: i64,
    msg_id: i32,
    view: Option<PollView>,
}

thread_local! {
    static ACTIVE: RefCell<Option<ActivePoll>> = const { RefCell::new(None) };
}

pub fn wire(window: &AppWindow) {
    window.on_poll_close(|| {
        ACTIVE.with(|a| *a.borrow_mut() = None);
        if let Some(ui) = ui() {
            ui.set_poll_open(false);
        }
    });
    window.on_poll_vote(|index| {
        let Ok(index) = usize::try_from(index) else { return };
        let Some((peer, msg_id, options)) = ACTIVE.with(|a| {
            let guard = a.borrow();
            let active = guard.as_ref()?;
            let view = active.view.as_ref()?;
            if view.closed {
                return None;
            }
            let target = view.options.get(index)?;
            let next_options = if view.multiple_choice {
                let mut chosen: Vec<Vec<u8>> = view
                    .options
                    .iter()
                    .filter(|o| o.chosen)
                    .map(|o| o.option.clone())
                    .collect();
                if target.chosen {
                    chosen.retain(|o| o != &target.option);
                } else {
                    chosen.push(target.option.clone());
                }
                chosen
            } else if target.chosen {
                Vec::new()
            } else {
                vec![target.option.clone()]
            };
            Some((active.peer, active.msg_id, next_options))
        }) else {
            return;
        };
        if let Some(ui) = ui() {
            ui.set_poll_loading(true);
            ui.set_poll_error(SharedString::new());
        }
        run(
            async move {
                chats::send_vote(tg(), peer, msg_id, options).await?;
                chats::get_poll(tg(), peer, msg_id).await
            },
            move |result| match result {
                Ok(Some(view)) => show_view(peer, msg_id, view),
                Ok(None) => {
                    if let Some(ui) = ui() {
                        ui.set_poll_loading(false);
                        ui.set_poll_error(tr!("Could not load poll").into());
                    }
                }
                Err(err) => {
                    if let Some(ui) = ui() {
                        ui.set_poll_loading(false);
                        ui.set_poll_error(format::error(&err).into());
                    }
                }
            },
        );
    });
}

/// Opens the poll modal for `msg_id` in `peer`.
pub fn open(peer: i64, msg_id: i32) {
    ACTIVE.with(|a| {
        *a.borrow_mut() = Some(ActivePoll { peer, msg_id, view: None });
    });
    if let Some(ui) = ui() {
        ui.set_poll_question(tr!("Poll").into());
        ui.set_poll_meta(SharedString::new());
        ui.set_poll_error(SharedString::new());
        ui.set_poll_closed(false);
        ui.set_poll_loading(true);
        ui.set_poll_options(ModelRc::new(VecModel::default()));
        ui.set_poll_open(true);
        ui.invoke_focus_keys();
    }
    run(
        async move { chats::get_poll(tg(), peer, msg_id).await },
        move |result| {
            let still_open = ACTIVE.with(|a| {
                a.borrow()
                    .as_ref()
                    .is_some_and(|p| p.peer == peer && p.msg_id == msg_id)
            });
            if !still_open {
                return;
            }
            match result {
                Ok(Some(view)) => show_view(peer, msg_id, view),
                Ok(None) => {
                    if let Some(ui) = ui() {
                        ui.set_poll_loading(false);
                        ui.set_poll_error(tr!("Could not load poll").into());
                    }
                }
                Err(err) => {
                    if let Some(ui) = ui() {
                        ui.set_poll_loading(false);
                        ui.set_poll_error(format::error(&err).into());
                    }
                }
            }
        },
    );
}

fn show_view(peer: i64, msg_id: i32, view: PollView) {
    let total = view.total_voters.max(0);
    let mut tags = Vec::new();
    if view.closed {
        tags.push(tr!("Poll closed"));
    } else if view.quiz {
        tags.push(tr!("Quiz"));
    } else if view.multiple_choice {
        tags.push(tr!("Multiple choice"));
    }
    if total > 0 {
        tags.push(tr!("{} votes", total));
    } else {
        tags.push(tr!("No votes yet"));
    }
    let meta = tags.join(" · ");
    let items: Vec<PollOptionItem> = view
        .options
        .iter()
        .map(|o| PollOptionItem {
            text: o.text.as_str().into(),
            voters: o.voters.max(0),
            percent: if total > 0 {
                (o.voters.max(0) as f32 / total as f32).clamp(0.0, 1.0)
            } else {
                0.0
            },
            chosen: o.chosen,
            correct: o.correct,
        })
        .collect();
    if let Some(ui) = ui() {
        ui.set_poll_question(view.question.as_str().into());
        ui.set_poll_meta(meta.into());
        ui.set_poll_closed(view.closed);
        ui.set_poll_loading(false);
        ui.set_poll_error(SharedString::new());
        ui.set_poll_options(ModelRc::new(VecModel::from(items)));
    }
    ACTIVE.with(|a| {
        *a.borrow_mut() = Some(ActivePoll { peer, msg_id, view: Some(view) });
    });
}
