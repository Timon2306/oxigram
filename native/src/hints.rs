//! Link hints, as in Vimium: `f` puts a label on everything the mouse could
//! click, typing the label clicks there. The targets are found by walking
//! Slint's item tree, so new buttons get a label without any work here.

use std::cell::RefCell;
use std::time::Duration;

use i_slint_core::items::{Clip, Flickable, TextInput, TouchArea};
use i_slint_core::item_tree::ItemRc;
use i_slint_core::lengths::{LogicalPoint, LogicalRect};
use i_slint_core::window::WindowInner;
use slint::platform::{PointerEventButton, WindowEvent};
use slint::{ComponentHandle, LogicalPosition, ModelRc, VecModel};

use crate::{AppWindow, Hint};

/// Home row first.
const ALPHABET: &[u8] = b"sadfjklewcmpgh";
/// An area over this share of the window is a backdrop, not a button.
const BACKDROP: f32 = 0.45;
/// Thinner areas are scroll bars and the like.
const THINNEST: f32 = 16.0;

struct Target {
    label: String,
    /// Where the label is drawn (the top left of the visible part).
    corner: (f32, f32),
    /// Where the click goes.
    point: (f32, f32),
}

#[derive(Default)]
struct State {
    targets: Vec<Target>,
    typed: String,
    button: Option<PointerEventButton>,
}

thread_local! {
    static STATE: RefCell<State> = RefCell::default();
}

/// Something on screen that takes clicks: its visible part.
struct Area {
    rect: LogicalRect,
    wanted: bool,
}

/// All items in paint order: later ones are drawn over earlier ones.
fn walk(item: &ItemRc, clip: LogicalRect, window: LogicalRect, areas: &mut Vec<Area>) {
    let geometry = item.geometry();
    let rect = LogicalRect::new(item.map_to_window(geometry.origin), geometry.size);
    let visible = rect.intersection(&clip);
    let touch = item.downcast::<TouchArea>().map(|area| area.as_pin_ref().enabled());
    let field = item.downcast::<TextInput>().map(|field| {
        let field = field.as_pin_ref();
        field.enabled() && !field.read_only()
    });
    if (touch == Some(true) || field == Some(true))
        && let Some(rect) = visible
    {
        let wanted = rect.width() >= THINNEST
            && rect.height() >= THINNEST
            && rect.area() < window.area() * BACKDROP;
        areas.push(Area { rect, wanted });
    }
    // Clip is also what `visible: false` becomes.
    let clips = item.downcast::<Clip>().is_some_and(|c| c.as_pin_ref().clip())
        || item.downcast::<Flickable>().is_some();
    let clip = if clips { visible.unwrap_or_default() } else { clip };
    let mut child = item.first_child();
    while let Some(item) = child {
        walk(&item, clip, window, areas);
        child = item.next_sibling();
    }
}

/// A point of area `index` that nothing drawn later covers.
fn free_point(areas: &[Area], index: usize) -> Option<LogicalPoint> {
    let r = areas[index].rect;
    [(0.5, 0.5), (0.15, 0.5), (0.85, 0.5), (0.5, 0.15), (0.5, 0.85), (0.08, 0.08), (0.92, 0.92)]
        .iter()
        .map(|(x, y)| LogicalPoint::new(r.min_x() + r.width() * x, r.min_y() + r.height() * y))
        .find(|p| !areas[index + 1..].iter().any(|over| over.rect.contains(*p)))
}

/// Prefix-free labels, all of one length.
fn labels(count: usize) -> impl Iterator<Item = String> {
    let base = ALPHABET.len();
    let mut length = 1;
    while base.pow(length) < count {
        length += 1;
    }
    (0..count).map(move |mut n| {
        let mut label = vec![0; length as usize];
        for c in label.iter_mut().rev() {
            *c = ALPHABET[n % base];
            n /= base;
        }
        String::from_utf8(label).unwrap_or_default()
    })
}

fn collect(window: &slint::Window) -> Vec<Target> {
    let Some(tree) = WindowInner::from_pub(window).try_component() else { return Vec::new() };
    let root = ItemRc::new_root(tree);
    let size = window.size().to_logical(window.scale_factor());
    let screen = LogicalRect::new(
        LogicalPoint::new(0.0, 0.0),
        i_slint_core::lengths::LogicalSize::new(size.width, size.height),
    );
    let mut areas = Vec::new();
    walk(&root, screen, screen, &mut areas);
    let mut found: Vec<(LogicalPoint, LogicalPoint)> = (0..areas.len())
        .filter(|&i| areas[i].wanted)
        .filter_map(|i| Some((areas[i].rect.origin, free_point(&areas, i)?)))
        .collect();
    // One label per spot (a field and its frame): the one drawn on top stays.
    let near = |a: LogicalPoint, b: LogicalPoint| (a.x - b.x).abs() < 16.0 && (a.y - b.y).abs() < 12.0;
    let mut at = 0;
    while at < found.len() {
        if found[at + 1..].iter().any(|later| near(later.0, found[at].0)) {
            found.remove(at);
        } else {
            at += 1;
        }
    }
    // Reading order, so the labels do not jump around.
    found.sort_by(|a, b| (a.0.y, a.0.x).partial_cmp(&(b.0.y, b.0.x)).unwrap_or(std::cmp::Ordering::Equal));
    found
        .iter()
        .zip(labels(found.len()))
        .map(|((corner, point), label)| Target {
            label,
            corner: (corner.x, corner.y),
            point: (point.x, point.y),
        })
        .collect()
}

fn show(ui: &AppWindow) {
    let hints: Vec<Hint> = STATE.with(|state| {
        let state = state.borrow();
        state
            .targets
            .iter()
            .filter(|t| t.label.starts_with(&state.typed))
            .map(|t| Hint {
                x: t.corner.0,
                y: t.corner.1,
                label: t.label[state.typed.len()..].to_uppercase().into(),
            })
            .collect()
    });
    ui.set_hinting(!hints.is_empty());
    ui.set_hints(ModelRc::new(VecModel::from(hints)));
}

fn stop(ui: &AppWindow) {
    STATE.with(|state| *state.borrow_mut() = State::default());
    show(ui);
}

/// `f` (left click) and `F` (right click: the context menu).
pub fn start(ui: &AppWindow, menu: bool) {
    let targets = collect(ui.window());
    STATE.with(|state| {
        let button = if menu { PointerEventButton::Right } else { PointerEventButton::Left };
        *state.borrow_mut() = State { targets, typed: String::new(), button: Some(button) };
    });
    show(ui);
}

/// A key while the labels are up: `None` is Esc, anything unknown also leaves.
pub fn key(ui: &AppWindow, key: Option<char>) {
    let chosen = STATE.with(|state| {
        let mut state = state.borrow_mut();
        match key {
            Some('\u{8}') => {
                state.typed.pop();
                return Some(None);
            }
            Some(key) => state.typed.push(key.to_ascii_lowercase()),
            None => return None,
        }
        if !state.targets.iter().any(|t| t.label.starts_with(&state.typed)) {
            return None;
        }
        let point = state.targets.iter().find(|t| t.label == state.typed).map(|t| t.point);
        Some(point.zip(state.button))
    });
    match chosen {
        Some(None) => show(ui),
        Some(Some((point, button))) => {
            stop(ui);
            click(ui, point, button);
        }
        None => stop(ui),
    }
}

/// A real click, after the key event that asked for it is done.
pub fn click(ui: &AppWindow, point: (f32, f32), button: PointerEventButton) {
    let weak = ui.as_weak();
    slint::Timer::single_shot(Duration::ZERO, move || {
        let Some(ui) = weak.upgrade() else { return };
        let position = LogicalPosition::new(point.0, point.1);
        let window = ui.window();
        window.dispatch_event(WindowEvent::PointerMoved { position });
        window.dispatch_event(WindowEvent::PointerPressed { position, button });
        window.dispatch_event(WindowEvent::PointerReleased { position, button });
        // Lists hold a press back for a moment (it may be a drag): leave only
        // after it is through, so no hover stays behind.
        let weak = ui.as_weak();
        slint::Timer::single_shot(Duration::from_millis(200), move || {
            if let Some(ui) = weak.upgrade() {
                ui.window().dispatch_event(WindowEvent::PointerExited);
            }
        });
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn labels_are_distinct_and_prefix_free() {
        for count in [1, 14, 15, 197] {
            let all: Vec<String> = labels(count).collect();
            assert_eq!(all.len(), count);
            let distinct: std::collections::HashSet<_> = all.iter().collect();
            assert_eq!(distinct.len(), count);
            assert!(all.iter().all(|l| l.len() == all[0].len()));
        }
    }
}
