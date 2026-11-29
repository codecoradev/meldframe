//! The rig of the canvas tests: the files the windows draw, and the helpers that drive a headless window and read the rectangles
//! of its elements back.

use meldframe_app::{Action, App, CameraOp};
use meldframe_camera::Rect;
use meldframe_desktop::{State, headless};
use meldframe_protocol::Node;
use meldframe_ui_rune::BAR_HEIGHT;
use rune::Runtime;
use serde_json::json;

use super::fixture_nodes;

pub fn fixture() -> State {
    State::with_nodes(fixture_nodes(), true)
}

/// A column with two children in the flow and a free rectangle, the layout on the canvas on.
pub fn flow() -> State {
    let nodes: Vec<Node> = serde_json::from_value(json!([
        {"id": "col", "type": "frame", "x": 0, "y": 0, "w": 200, "h": 300, "layout": "column"},
        {"id": "c1", "type": "rect", "parentId": "col", "w": 50, "h": 20},
        {"id": "c2", "type": "rect", "parentId": "col", "x": 0, "w": 50, "h": 20},
        {"id": "free", "type": "rect", "x": 400, "y": 0, "w": 50, "h": 20}
    ]))
    .expect("parses");
    let mut state = State::with_nodes(nodes, true);
    state.set_layout_on_canvas(true);
    state
}

pub fn runtime(make: fn() -> State) -> Runtime<State> {
    headless::runtime(make)
}

pub fn camera(op: CameraOp) -> Action {
    Action::Camera { op }
}

/// Send actions the way the shell does, then draw.
pub fn act(rt: &mut Runtime<State>, actions: Vec<Action>) {
    rt.update(|s, _| actions.into_iter().for_each(|a| s.act(a)));
    rt.frame(0.0);
}

/// The rectangle of the element with this key in the window, as the runtime reports it: `[x, y, w, h]` in points.
pub fn rect(rt: &Runtime<State>, key: &str) -> Option<[f32; 4]> {
    rt.elements()
        .into_iter()
        .find(|e| e.key.as_deref() == Some(key))
        .map(|e| e.rect)
}

pub fn keys(rt: &Runtime<State>) -> Vec<String> {
    rt.elements().into_iter().filter_map(|e| e.key).collect()
}

/// A rectangle of the canvas (points from its top left corner) as a rectangle of the window: the canvas is under the bar.
pub fn in_window(r: &Rect) -> [f32; 4] {
    [r.x as f32, r.y as f32 + BAR_HEIGHT, r.w as f32, r.h as f32]
}

pub fn near(a: [f32; 4], b: [f32; 4]) -> bool {
    a.iter().zip(b).all(|(x, y)| (x - y).abs() < 0.01)
}

#[track_caller]
pub fn assert_rect(rt: &Runtime<State>, key: &str, want: &Rect) {
    let got = rect(rt, key).unwrap_or_else(|| panic!("no element keyed {key}: {:?}", keys(rt)));
    assert!(
        near(got, in_window(want)),
        "{key} is at {got:?} and the app layer's rectangle is {:?}",
        in_window(want)
    );
}

pub fn app(rt: &Runtime<State>) -> &App {
    rt.state.app()
}

pub fn press(rt: &mut Runtime<State>, x: f32, y: f32) {
    rt.pointer_down(x, y + BAR_HEIGHT);
    rt.frame(0.0);
}

pub fn drag_to(rt: &mut Runtime<State>, x: f32, y: f32) {
    rt.pointer_move(x, y + BAR_HEIGHT);
    rt.frame(0.0);
}

pub fn release(rt: &mut Runtime<State>, x: f32, y: f32) {
    rt.pointer_up(x, y + BAR_HEIGHT);
    rt.frame(0.0);
}

pub fn click(rt: &mut Runtime<State>, x: f32, y: f32) {
    press(rt, x, y);
    release(rt, x, y);
}
