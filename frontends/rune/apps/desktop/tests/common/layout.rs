//! What the parity tests of a laid-out canvas (`parity_layout_interaction.rs`, `parity_layout_gestures.rs`) share: a column of three
//! children and a hug frame with a text, the editor root over it with the layout off or on, and the reads and gestures of the pointer
//! that they ask the app layer about.

use meldframe_app::Action;
use meldframe_desktop::editor::Root;
use meldframe_desktop::headless;
use meldframe_protocol::Node;
use rune::{Key, KeyEvent, Mods, PhysicalKeyCode};
use serde_json::{Value, json};

use super::design::*;
use super::parity::*;

pub const SIZE: (f32, f32) = (1440.0, 900.0);

/// A column at (100, 100) with padding 20 and gap 10, three 200 by 60 children (their stored x and y are seeds that the layout
/// ignores) and, to its right, a hug frame with a text.
pub fn file() -> Vec<Node> {
    let kid = |id: &str, y: u32, pos: &str| json!({"id": id, "name": id, "type": "rect", "parentId": "col", "pos": pos, "x": 20, "y": y, "w": 200, "h": 60, "fill": "#e5484d"});
    serde_json::from_value(json!([
        {"id": "col", "name": "Column", "type": "frame", "pos": "a0", "x": 100, "y": 100, "w": 300, "h": 400, "fill": "#5b4a2e",
         "layout": "column", "padding": 20, "gap": 10},
        kid("a", 20, "a0"), kid("b", 120, "a1"), kid("c", 240, "a2"),
        {"id": "hug", "name": "Hug", "type": "frame", "pos": "a1", "x": 450, "y": 100, "w": 100, "h": 50, "fill": "#8e4ec6",
         "layout": "row", "padding": 10, "sw": "hug", "sh": "hug"},
        {"id": "txt", "name": "Text", "type": "text", "parentId": "hug", "pos": "a0", "x": 0, "y": 0, "w": 60, "h": 20,
         "text": "Hello flow", "fontSize": 16, "fill": "#ffffff", "sw": "hug", "sh": "hug"}
    ]))
    .expect("the nodes parse")
}

/// The editor root over the file, with the layout on the canvas as the host left it (off) or on.
pub fn laid(layout: bool) -> Rt {
    let mut rt = headless::runtime_of(Root::Editor, SIZE, move || {
        let mut s = state_of(file(), Vec::new());
        s.set_layout_on_canvas(layout);
        s
    });
    settle(&mut rt);
    rt
}

pub fn drawn(rt: &Rt, id: &str) -> (f64, f64, f64, f64) {
    let r = rt.state.app().world_rect(id).expect("the node is drawn");
    (r.x, r.y, r.w, r.h)
}

/// The centre of the box the canvas draws for `id`, in world points.
pub fn centre(rt: &Rt, id: &str) -> (f64, f64) {
    let (x, y, w, h) = drawn(rt, id);
    (x + w / 2.0, y + h / 2.0)
}

/// The children of `parent` in the order of the flow (`pos`, then id), which is the order the layout draws them in.
pub fn flow(rt: &Rt, parent: &str) -> Vec<String> {
    let mut kids: Vec<(String, String)> = rt
        .state
        .app()
        .nodes()
        .iter()
        .filter(|n| n.parent_id.as_deref() == Some(parent))
        .map(|n| (n.pos.clone(), n.id.clone()))
        .collect();
    kids.sort();
    kids.into_iter().map(|(_, id)| id).collect()
}

pub fn stored(rt: &Rt, id: &str) -> (f64, f64) {
    let n = node(rt, id).expect("the node");
    (n.x, n.y)
}

pub fn field(rt: &Rt, id: &str, name: &str) -> Value {
    serde_json::to_value(node(rt, id).expect("the node")).expect("data")[name].clone()
}

#[track_caller]
pub fn near(a: f64, b: f64, tol: f64, what: &str) {
    assert!(
        (a - b).abs() <= tol,
        "{what}: {a} is not within {tol} of {b}"
    );
}

pub fn select(rt: &mut Rt, ids: &[&str]) {
    act(
        rt,
        vec![Action::Select {
            ids: ids.iter().map(|s| (*s).to_owned()).collect(),
        }],
    );
}

/// A drag with the pointer down at a window point, moved to another and held: `during` looks at the window while the pointer is down,
/// and the pointer is released after it (so a failed check does not leave a gesture open).
pub fn hold_window(rt: &mut Rt, from: (f32, f32), to: (f32, f32), during: impl FnOnce(&Rt)) {
    rt.pointer_down(from.0, from.1);
    settle(rt);
    rt.pointer_move((from.0 + to.0) / 2.0, (from.1 + to.1) / 2.0);
    settle(rt);
    rt.pointer_move(to.0, to.1);
    settle(rt);
    during(rt);
    rt.pointer_up(to.0, to.1);
    settle(rt);
}

/// [`hold_window`] between two world points.
pub fn hold(rt: &mut Rt, from: (f64, f64), to: (f64, f64), during: impl FnOnce(&Rt)) {
    let (a, b) = (on_window(rt, from), on_window(rt, to));
    hold_window(rt, a, b, during);
}

/// The middle of the element keyed `key`, as a window point.
pub fn middle(rt: &Rt, key: &str) -> (f32, f32) {
    let r = must(rt, key).rect;
    (r[0] + r[2] / 2.0, r[1] + r[3] / 2.0)
}

pub fn control() -> Mods {
    Mods {
        cmd: true,
        ctrl: true,
        ..Mods::default()
    }
}

/// "Auto layout on canvas" the way a person turns it on or off: Control and K, the words, Return. Says what the palette showed for it.
pub fn toggle_layout(rt: &mut Rt) -> String {
    rt.key_with(
        KeyEvent {
            key: Key::Command('k'),
            mods: control(),
        },
        PhysicalKeyCode::KeyK,
        None,
    );
    settle(rt);
    for ch in "auto layout".chars() {
        press(rt, Key::Text(ch.to_string()));
    }
    let row = rt
        .elements()
        .into_iter()
        .filter(|e| e.role == "option")
        .min_by(|a, b| a.rect[1].total_cmp(&b.rect[1]))
        .expect("the palette lists the entry");
    let shown: Vec<String> = rt
        .elements()
        .into_iter()
        .filter(|e| e.path.starts_with(&row.path))
        .filter_map(|e| e.text.or(e.label))
        .collect();
    press(rt, Key::Enter);
    shown.join(" | ")
}

pub fn locked(rt: &Rt, field: &str) -> bool {
    !input(rt, field).focusable
}

/// Whether the choice keyed `key` of a segmented control is the one chosen (a radio that is checked).
pub fn chosen(rt: &Rt, key: &str) -> bool {
    fn find(n: &Value, key: &str) -> Option<Value> {
        if n["key"] == key {
            return Some(n.clone());
        }
        n["children"].as_array()?.iter().find_map(|c| find(c, key))
    }
    find(&rt.accessibility_json(), key)
        .unwrap_or_else(|| panic!("no accessibility node keyed {key}"))["states"]
        .as_array()
        .is_some_and(|s| s.iter().any(|v| v == "checked" || v == "pressed"))
}
