//! What the parity tests of the editor (`parity_editor.rs`, `parity_editor_keys.rs`) share: a file of a frame with a fill, a box, its
//! twin and a text, the editor root over it with the test's clock, and short reads of the app layer.

use meldframe_app::{Action, Overlay, Tool};
use meldframe_desktop::editor::Root;
use meldframe_desktop::headless;
use meldframe_protocol::{Command, Node};
use rune::{Key, KeyEvent, Mods, PhysicalKeyCode};
use serde_json::{Value, json};

use super::design::*;
use super::parity::*;

/// The window's wall clock for a test that does not move it: it stands still.
pub fn clock() -> u64 {
    1_000
}

/// The page frame of `design::file` with a colour and a text: a frame with a fill, a rectangle, its twin, a row frame and a text.
pub fn nodes() -> Vec<Node> {
    serde_json::from_value(json!([
        {"id": "root", "type": "frame", "name": "Page", "x": 0, "y": 0, "w": 800, "h": 560, "fill": "#12ab34"},
        {"id": "r1", "type": "rect", "name": "Box", "parentId": "root", "x": 10.5, "y": 20, "w": 100, "h": 50, "fill": "#ab1234"},
        {"id": "r2", "type": "rect", "name": "Twin", "parentId": "root", "x": 200, "y": 20, "w": 100, "h": 50, "fill": "#3412ab"},
        {"id": "t1", "type": "text", "name": "Title", "parentId": "root", "x": 400, "y": 10, "w": 100, "h": 30, "text": "Hello", "fontSize": 24, "fill": "#ffffff"}
    ]))
    .expect("the nodes parse")
}

/// The editor over [`nodes`], live, with nothing selected and a clock that stands still.
pub fn live() -> Rt {
    live_with(clock)
}

/// [`live`] with a clock of the test's own: a test that moves the clock keeps it in a static of its own, so that no other test of
/// the binary, which runs beside it, shares it.
pub fn live_with(clock: fn() -> u64) -> Rt {
    let mut rt = headless::runtime_of(Root::Editor, WINDOW, move || {
        let mut s = state_of(nodes(), Vec::new());
        s.set_clock(clock);
        s
    });
    settle(&mut rt);
    rt
}

pub fn tool(rt: &Rt) -> Tool {
    rt.state.app().state().tool
}

pub fn selection(rt: &Rt) -> Vec<String> {
    rt.state.app().state().selection.clone()
}

pub fn overlay(rt: &Rt) -> Option<Overlay> {
    rt.state.app().state().overlay
}

pub fn field(rt: &Rt, id: &str, name: &str) -> Value {
    serde_json::to_value(node(rt, id).expect("the node")).expect("data")[name].clone()
}

pub fn command(v: Value) -> Command {
    serde_json::from_value(v).expect("a command")
}

pub fn select(rt: &mut Rt, ids: &[&str]) {
    act(
        rt,
        vec![Action::Select {
            ids: ids.iter().map(|s| (*s).to_owned()).collect(),
        }],
    );
}

pub fn ctrl() -> Mods {
    Mods {
        cmd: true,
        ctrl: true,
        ..Mods::default()
    }
}

/// Control and K, as the window on Linux gets it.
pub fn palette(rt: &mut Rt) {
    rt.key_with(
        KeyEvent {
            key: Key::Command('k'),
            mods: ctrl(),
        },
        PhysicalKeyCode::KeyK,
        None,
    );
    settle(rt);
    assert_eq!(overlay(rt), Some(Overlay::Palette));
}

pub fn text(rt: &mut Rt, s: &str) {
    press(rt, Key::Text(s.into()));
}

/// The ids of the nodes that are not in `known`.
pub fn made(rt: &Rt, known: &[String]) -> Vec<Node> {
    rt.state
        .app()
        .nodes()
        .iter()
        .filter(|n| !known.contains(&n.id))
        .cloned()
        .collect()
}

pub fn ids(rt: &Rt) -> Vec<String> {
    rt.state
        .app()
        .nodes()
        .iter()
        .map(|n| n.id.clone())
        .collect()
}

#[track_caller]
pub fn near(a: f64, b: f64, tol: f64, what: &str) {
    assert!(
        (a - b).abs() <= tol,
        "{what}: {a} is not within {tol} of {b}"
    );
}
