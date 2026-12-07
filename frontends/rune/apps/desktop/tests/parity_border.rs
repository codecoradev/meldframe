//! Remove border through the editor root's window (E8.3.12, the Rune counterpart of `packages/web-panels/scripts/border-remove-e2e.mjs`):
//! the button shows only with a border, one press is one op (the command the width field sends), the canvas stops drawing the border,
//! the focus is on the width field, one undo brings all three fields back, Enter on the focused button does the same, and an agent's
//! op with the same command gives the same node. The panel's own rules are `properties-ui-rune/decoration.rs`; the pixels of a
//! border are `canvas-ui-rune/border_remove.rs`. Headless on Linux, the real app layer; no macOS window and no screen reader.

use canvas_ui_rune::paint;
use meldframe_protocol::{Command, Node};
use rune::Key;
use rune::shape::Op;
use serde_json::{Value, json};

#[allow(dead_code)]
mod common;
use common::design::*;
use common::parity::*;

const BORDER: &str = r##"{"width": 2, "color": "#3366cc", "position": "center"}"##;

fn file() -> Vec<Node> {
    let rect = |id: &str, x: u32, border: bool| -> Value {
        let mut n = json!({"id": id, "name": id, "type": "rect", "parentId": "root", "x": x, "y": 20, "w": 100, "h": 50,
            "fill": "#cccccc"});
        if border {
            n["border"] = serde_json::from_str(BORDER).expect("json");
        }
        n
    };
    serde_json::from_value(json!([
        {"id": "root", "type": "frame", "name": "Page", "x": 0, "y": 0, "w": 800, "h": 560},
        rect("plain", 10, false),
        rect("bord", 200, true),
        rect("twin", 400, true)
    ]))
    .expect("the nodes parse")
}

/// How many borders the painter hands to Rune for the file as it is now.
fn strokes(rt: &Rt) -> usize {
    paint(&rt.state.app().scene())
        .ops
        .iter()
        .filter(|op| matches!(op, Op::Stroke { .. }))
        .count()
}

fn width_of(rt: &Rt, id: &str) -> f64 {
    let n = node(rt, id).expect("the node");
    serde_json::to_value(&n).expect("data")["border"]["width"]
        .as_f64()
        .unwrap_or(0.0)
}

fn border_of(rt: &Rt, id: &str) -> Value {
    serde_json::to_value(node(rt, id).expect("the node")).expect("data")["border"].clone()
}

/// A press and a release on the part of the button that the right card shows: the button's own middle is outside the card (the
/// known gap below), and the card clips what is outside it, so a press there meets nothing.
#[track_caller]
fn press_remove(rt: &mut Rt) {
    let (b, card) = (
        must(rt, "prop-border-remove").rect,
        must(rt, "right-card").rect,
    );
    let right = b[0] + b[2];
    let (lo, hi) = (b[0], right.min(card[0] + card[2]));
    assert!(
        hi > lo,
        "no part of the button is inside the card: {b:?} in {card:?}"
    );
    let (x, y) = ((lo + hi) / 2.0, b[1] + b[3] / 2.0);
    rt.pointer_down(x, y);
    rt.pointer_up(x, y);
    settle(rt);
}

fn the_op(rt: &Rt) -> Command {
    let sent = ops(rt);
    assert_eq!(sent.len(), 1, "exactly one op: {sent:?}");
    sent[0].clone()
}

#[test]
fn a_node_with_no_border_has_no_remove_button_and_no_position_control() {
    let rt = window_with(file(), &["plain"]);
    assert!(
        element(&rt, "prop-border-width").is_some(),
        "the section is there"
    );
    assert!(element(&rt, "prop-border-remove").is_none());
    assert!(element(&rt, "prop-border-position").is_none());
}

#[test]
fn a_node_with_a_border_has_the_button_named_24_points_after_the_position_control_and_the_canvas_draws_the_border()
 {
    let rt = window_with(file(), &["bord"]);
    let remove = must(&rt, "prop-border-remove");
    assert_eq!(remove.label.as_deref(), Some("Remove border"));
    // The button is a mini icon button; its hit area is what the pointer meets, which the kit sets to the 24 points of a hit area.
    assert!(
        remove.rect[2] >= 24.0 && remove.rect[3] >= 24.0,
        "{:?}",
        remove.rect
    );
    let position = must(&rt, "prop-border-position");
    assert!(
        position.rect[0] + position.rect[2] <= remove.rect[0] + 0.01,
        "the position control comes first: {:?} then {:?}",
        position.rect,
        remove.rect
    );
    assert_eq!(shown(&rt, "prop-border-width"), "2");
    assert_eq!(
        strokes(&rt),
        2,
        "the canvas draws the two borders of the file"
    );
}

#[test]
fn the_button_removes_the_border_with_one_op_the_canvas_draws_none_and_the_focus_is_on_the_width_field()
 {
    let mut rt = window_with(file(), &["bord"]);
    let before = border_of(&rt, "bord");
    let builds = rt.state.shape().builds();
    press_remove(&mut rt);

    // One op, the command of the width field: the border with its width 0 and its colour and position as they were.
    let op = the_op(&rt);
    let Command::UpdateNode { id, .. } = &op else {
        panic!("not an update: {op:?}")
    };
    assert_eq!(id, "bord");
    let after = border_of(&rt, "bord");
    assert_eq!(after["width"], 0.0);
    assert_eq!(after["color"], before["color"]);
    assert_eq!(after["position"], before["position"]);
    assert_eq!(width_of(&rt, "twin"), 2.0, "no other node was touched");

    // The panel, the canvas and the focus agree.
    assert!(
        element(&rt, "prop-border-remove").is_none(),
        "the button goes with the border"
    );
    assert!(
        element(&rt, "prop-border-position").is_none(),
        "and so does the position control"
    );
    assert_eq!(shown(&rt, "prop-border-width"), "0");
    assert_eq!(
        strokes(&rt),
        1,
        "the canvas draws only the twin's border now"
    );
    assert!(
        rt.state.shape().builds() > builds,
        "the canvas was drawn again"
    );
    let focus = focused(&rt).expect("the focus did not fall to the page");
    assert_eq!(focus, "input", "the focus is in a field");
    assert!(
        rt.elements()
            .into_iter()
            .find(|e| e.focused)
            .is_some_and(|e| e.path.contains("prop-border-width/")),
        "and the field is the width field"
    );
}

#[test]
fn one_undo_brings_width_colour_and_position_back_in_the_file_the_panel_and_the_canvas() {
    let mut rt = window_with(file(), &["bord"]);
    let before = border_of(&rt, "bord");
    press_remove(&mut rt);
    assert_eq!(strokes(&rt), 1);
    // The focus is in the width field, which keeps Control and Z for its own text; the bar's Undo button is the person's other way.
    click(&mut rt, "undo");
    assert_eq!(
        border_of(&rt, "bord"),
        before,
        "one undo brings all three back"
    );
    assert_eq!(shown(&rt, "prop-border-width"), "2");
    assert!(
        element(&rt, "prop-border-remove").is_some(),
        "the button is back"
    );
    assert_eq!(strokes(&rt), 2, "and the canvas draws the border again");
    // It was one step: nothing more is left to undo of the removal.
    click(&mut rt, "undo");
    assert_eq!(
        border_of(&rt, "bord"),
        before,
        "a second undo does not go further than this edit"
    );
}

#[test]
fn enter_on_the_focused_button_removes_the_border_the_focus_lands_on_the_width_field_and_one_undo_brings_it_back()
 {
    let mut rt = window_with(file(), &["bord"]);
    let before = border_of(&rt, "bord");
    tab_to(&mut rt, "prop-border-remove");
    assert!(
        ops(&rt).is_empty(),
        "reaching the button by Tab sends nothing"
    );
    press(&mut rt, Key::Enter);
    let _ = the_op(&rt);
    assert_eq!(width_of(&rt, "bord"), 0.0);
    assert!(element(&rt, "prop-border-remove").is_none());
    assert!(
        rt.elements()
            .into_iter()
            .find(|e| e.focused)
            .is_some_and(|e| e.path.contains("prop-border-width/")),
        "the focus is on the width field"
    );
    click(&mut rt, "undo");
    assert_eq!(border_of(&rt, "bord"), before);
}

#[test]
fn typing_0_in_the_width_field_sends_the_same_command_as_the_button() {
    let mut by_button = window_with(file(), &["bord"]);
    press_remove(&mut by_button);
    let mut typed = window_with(file(), &["bord"]);
    enter(&mut typed, "prop-border-width", "0");
    press(&mut typed, Key::Enter);
    assert_eq!(
        serde_json::to_value(the_op(&typed)).expect("data"),
        serde_json::to_value(the_op(&by_button)).expect("data")
    );
    assert_eq!(border_of(&typed, "bord"), border_of(&by_button, "bord"));
}

#[test]
fn an_agents_op_with_the_command_of_the_button_aimed_at_a_twin_gives_the_same_node_as_the_button() {
    let mut rt = window_with(file(), &["bord"]);
    press_remove(&mut rt);
    let Command::UpdateNode { patch: p, .. } = the_op(&rt) else {
        panic!("the button sends an update")
    };
    act(&mut rt, vec![from_another_actor(1, patch("twin", p))]);
    assert_eq!(
        width_of(&rt, "twin"),
        0.0,
        "the agent's op reached the twin"
    );
    let strip = |id: &str| {
        let mut v = shape_of(&node(&rt, id).expect("the node"));
        v.as_object_mut().expect("a node").remove("x");
        v
    };
    assert_eq!(
        strip("twin"),
        strip("bord"),
        "the twin is the node the button made, but for its place"
    );
}

#[test]
fn known_gap_the_remove_button_sticks_out_of_the_right_card_and_the_card_clips_it() {
    // The row of the position control and the button is wider than the card's 288 points: the button's 24 points start 8 before the
    // card's right edge, so its middle, where a person aims, is outside the card and meets nothing (the web copy's button is inside
    // its card). `properties-ui-rune` tests the panel in a window of its own width, where the button fits, so only the shell shows it.
    // This test pins the gap and fails when it closes: then `press_remove` aims at the middle, and this test goes.
    let mut rt = window_with(file(), &["bord"]);
    let (b, card) = (
        must(&rt, "prop-border-remove").rect,
        must(&rt, "right-card").rect,
    );
    let outside = (b[0] + b[2]) - (card[0] + card[2]);
    assert!(
        outside > 0.0,
        "the button is inside the card now: {b:?} in {card:?}"
    );
    let middle = (b[0] + b[2] / 2.0, b[1] + b[3] / 2.0);
    rt.pointer_down(middle.0, middle.1);
    rt.pointer_up(middle.0, middle.1);
    settle(&mut rt);
    assert!(
        ops(&rt).is_empty(),
        "a press on the middle of the button reaches it"
    );
    assert_eq!(width_of(&rt, "bord"), 2.0);
}
