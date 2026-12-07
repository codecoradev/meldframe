//! The weight and the alignment of a text and the Clip content switch of a frame, through the editor root's window (E8.3.12, the Rune
//! counterpart of `packages/web-panels/scripts/text-style-e2e.mjs`): what is offered to which kind of node, one op for a choice,
//! the keyboard, one undo each, an agent's change in the controls, a weight the file does not take, and what the canvas does with a
//! frame's clip. The panel's own rules are `properties-ui-rune/decoration.rs` and `appearance.rs`.
//!
//! Not asked, and why: the ink of a text on the canvas (a weight or an alignment drawn: the canvas draws no text, and the text
//! field does not apply a node's alignment, because the kit's `TextArea` offers none), and the server's 422 for a weight of 450 (the
//! app layer holds the weight to the nine before an op is made, which is asked here; the route is the server's). Headless on Linux,
//! the real app layer; no macOS window and no screen reader.

use meldframe_app::Action;
use meldframe_protocol::{Command, Node};
use rune::Key;
use serde_json::{Value, json};

#[allow(dead_code)]
mod common;
use common::design::*;
use common::parity::*;

fn file() -> Vec<Node> {
    serde_json::from_value(json!([
        {"id": "root", "type": "frame", "name": "Page", "x": 0, "y": 0, "w": 800, "h": 560},
        {"id": "t1", "type": "text", "name": "Title", "parentId": "root", "x": 20, "y": 20, "w": 200, "h": 30,
         "text": "Hello", "fontSize": 16},
        {"id": "r1", "type": "rect", "name": "Box", "parentId": "root", "x": 300, "y": 20, "w": 100, "h": 50},
        {"id": "f1", "type": "frame", "name": "Card", "parentId": "root", "x": 20, "y": 100, "w": 200, "h": 100},
        {"id": "over", "type": "rect", "name": "Over", "parentId": "f1", "x": 150, "y": 10, "w": 100, "h": 50}
    ]))
    .expect("the nodes parse")
}

/// One field of a node of the app layer, as the file's JSON names it.
fn field(rt: &Rt, id: &str, name: &str) -> Value {
    serde_json::to_value(node(rt, id).expect("the node")).expect("data")[name].clone()
}

fn weight(rt: &Rt) -> Value {
    field(rt, "t1", "fontWeight")
}

fn label(rt: &Rt, key: &str) -> String {
    must(rt, key).label.unwrap_or_default()
}

/// The patches of the ops the shell has for the transport, as JSON.
fn patches(rt: &Rt) -> Vec<Value> {
    ops(rt)
        .iter()
        .map(|c| match c {
            Command::UpdateNode { patch, .. } => serde_json::to_value(patch).expect("data"),
            other => panic!("an op that is no update: {other:?}"),
        })
        .collect()
}

#[test]
fn a_text_has_the_weight_menu_with_nine_weights_and_the_alignment_group_and_no_other_kind_has_them()
{
    let rt = window_with(file(), &["t1"]);
    assert!(element(&rt, "section-text").is_some());
    assert!(element(&rt, "prop-fontWeight").is_some(), "the weight");
    for side in ["left", "center", "right"] {
        assert!(
            element(&rt, &format!("prop-textAlign-{side}")).is_some(),
            "{side}"
        );
    }
    let mut rt = rt;
    click(&mut rt, "prop-fontWeight");
    let rows: Vec<String> = (1..=9)
        .map(|i| label(&rt, &format!("weight-{}", i * 100)))
        .collect();
    assert_eq!(rows.len(), 9);
    assert_eq!(rows[0], "Thin");
    assert_eq!(rows[8], "Black");
    press(&mut rt, Key::Escape);
    for other in ["r1", "f1"] {
        let rt = window_with(file(), &[other]);
        assert!(
            element(&rt, "section-text").is_none(),
            "{other} has no Text section"
        );
        assert!(element(&rt, "prop-fontWeight").is_none(), "{other}");
        assert!(element(&rt, "prop-textAlign-center").is_none(), "{other}");
    }
}

#[test]
fn a_weight_and_an_alignment_chosen_with_the_pointer_are_one_op_each_and_the_controls_follow() {
    let mut rt = window_with(file(), &["t1"]);
    click(&mut rt, "prop-fontWeight");
    click(&mut rt, "weight-700");
    assert_eq!(
        patches(&rt),
        [json!({"fontWeight": 700})],
        "one op: the weight"
    );
    assert_eq!(weight(&rt), 700);
    assert_eq!(label(&rt, "prop-fontWeight"), "Font weight, Bold");

    click(&mut rt, "prop-textAlign-center");
    assert_eq!(patches(&rt).len(), 2, "one op more");
    assert_eq!(patches(&rt)[1], json!({"textAlign": "center"}));
    assert_eq!(field(&rt, "t1", "textAlign"), "center");
    click(&mut rt, "prop-textAlign-right");
    assert_eq!(patches(&rt)[2], json!({"textAlign": "right"}));
    assert_eq!(field(&rt, "t1", "textAlign"), "right");
    // Nothing else of the node moved: the box is where it was, so the alignment is the text's inside its box.
    let n = node(&rt, "t1").expect("t1");
    assert_eq!((n.x, n.y, n.w, n.h), (20.0, 20.0, 200.0, 30.0));
}

#[test]
fn the_keyboard_works_the_controls_the_menu_opens_with_enter_and_a_row_is_chosen_with_the_arrows_and_the_alignment_with_the_arrow_keys()
 {
    let mut rt = window_with(file(), &["t1"]);
    // The menu: Enter on the button opens it with the focus in it, an arrow moves, Enter chooses.
    tab_to(&mut rt, "prop-fontWeight");
    press(&mut rt, Key::Enter);
    assert!(element(&rt, "weight-400").is_some(), "Enter opens the menu");
    let before = weight(&rt);
    press(&mut rt, Key::Down);
    press(&mut rt, Key::Enter);
    assert_ne!(
        weight(&rt),
        before,
        "an arrow and Enter chose another weight: {before} to {}",
        weight(&rt)
    );
    assert!(
        element(&rt, "weight-400").is_none(),
        "a row closes the menu"
    );
    assert_eq!(patches(&rt).len(), 1, "one op");

    // The alignment: the radio that is checked is the stop; an arrow chooses the next.
    tab_to(&mut rt, "prop-textAlign-left");
    press(&mut rt, Key::Right);
    assert_eq!(
        field(&rt, "t1", "textAlign"),
        "center",
        "the right arrow chose center"
    );
    press(&mut rt, Key::Left);
    assert_eq!(
        field(&rt, "t1", "textAlign"),
        "left",
        "and the left arrow chose left again"
    );
}

#[test]
fn one_undo_each_brings_back_the_old_weight_and_the_old_alignment_and_the_controls_follow() {
    let mut rt = window_with(file(), &["t1"]);
    let (w0, a0) = (weight(&rt), field(&rt, "t1", "textAlign"));
    click(&mut rt, "prop-fontWeight");
    click(&mut rt, "weight-700");
    click(&mut rt, "prop-textAlign-center");
    assert_eq!(patches(&rt).len(), 2, "the two choices were the two ops");
    click(&mut rt, "undo");
    assert_eq!(
        field(&rt, "t1", "textAlign"),
        a0,
        "the first undo takes the alignment back"
    );
    assert_eq!(weight(&rt), 700, "and not the weight");
    click(&mut rt, "undo");
    assert_eq!(weight(&rt), w0, "the second takes the weight back");
    assert_eq!(label(&rt, "prop-fontWeight"), "Font weight, Regular");
}

#[test]
fn a_weight_written_by_an_agent_shows_in_the_menu_button() {
    let mut rt = window_with(file(), &["t1"]);
    let agent = patch(
        "t1",
        serde_json::from_value(json!({"fontWeight": 900})).expect("a patch"),
    );
    act(&mut rt, vec![from_another_actor(1, agent)]);
    assert_eq!(weight(&rt), 900);
    assert_eq!(label(&rt, "prop-fontWeight"), "Font weight, Black");
}

#[test]
fn a_weight_the_file_does_not_take_sends_nothing_and_the_weight_stays() {
    let mut rt = window_with(file(), &["t1"]);
    let set = |value: u32| -> Action {
        serde_json::from_value(json!({
            "type": "setProperty", "id": "t1", "property": {"property": "fontWeight", "value": value}
        }))
        .expect("an action")
    };
    // The control: the same action with a weight of the nine is taken, so the refusal below is the weight's and not the action's.
    act(&mut rt, vec![set(500)]);
    assert_eq!(weight(&rt), 500);
    assert_eq!(ops(&rt).len(), 1);
    act(&mut rt, vec![set(450)]);
    assert_eq!(ops(&rt).len(), 1, "no op for a weight of 450");
    assert_eq!(weight(&rt), 500, "the node keeps its weight");
    assert!(
        label(&rt, "prop-fontWeight").starts_with("Font weight, "),
        "the menu still shows the file's weight"
    );
}

#[test]
fn a_frame_has_clip_content_and_no_other_kind_has_it_and_off_is_one_op_and_one_undo() {
    for other in ["t1", "r1"] {
        let rt = window_with(file(), &[other]);
        assert!(
            element(&rt, "prop-clip").is_none(),
            "{other} has no Clip content"
        );
    }
    let mut rt = window_with(file(), &["f1"]);
    assert_eq!(
        pressed(&rt, "prop-clip"),
        Some(true),
        "a frame clips by default"
    );
    click(&mut rt, "prop-clip");
    assert_eq!(patches(&rt), [json!({"clip": false})], "one op: clip false");
    assert_eq!(field(&rt, "f1", "clip"), false);
    assert_eq!(pressed(&rt, "prop-clip"), Some(false));
    click(&mut rt, "undo");
    assert_eq!(field(&rt, "f1", "clip"), true, "one undo brings it back");
    assert_eq!(pressed(&rt, "prop-clip"), Some(true));
}

#[test]
fn the_canvas_cuts_what_sticks_out_of_a_frame_that_clips_and_shows_it_once_the_clip_is_off() {
    let mut rt = window_with(file(), &["f1"]);
    let cut = must(&rt, "box-f1");
    assert!(
        cut.clips,
        "the frame is an element that cuts, since its child reaches out of it"
    );
    click(&mut rt, "prop-clip");
    assert!(
        element(&rt, "box-f1").is_none(),
        "with the clip off nothing is cut: the frame goes back into the flat shape and the child draws whole"
    );
    click(&mut rt, "undo");
    assert!(
        must(&rt, "box-f1").clips,
        "and the cut is back with the clip"
    );
}
