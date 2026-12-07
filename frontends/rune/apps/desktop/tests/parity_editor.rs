//! The editor through the editor root's window, the canvas and the cards (E8.3.12, the Rune counterpart of the first half of
//! `packages/web-e2e/scripts/editor-e2e.mjs`): a click selects, a drag moves a box and one undo takes it back, a north-west handle
//! resizes origin and size as one step, R and a drag draw one node, Delete and undo, a row of the Layers panel selects and the
//! Properties panel shows it, a name, a text that is no colour and an opacity in percent, and the tool buttons. The keys against the
//! focus, the server's answers, the palette and a capture are `parity_editor_keys.rs`. The text field is `text_field.rs`, the banners
//! and the toast `feedback.rs`, the keys `keys.rs`, `design_properties.rs` and `parity_shell_layout.rs`. Headless on Linux with the
//! real app layer: no server (the file is the one the shell holds and the ops are read from its outbox), no GPU, no macOS window, no
//! Chromium.

use meldframe_app::Tool;
use meldframe_protocol::NodeKind;
use rune::Key;
use serde_json::json;

#[allow(dead_code)]
mod common;
use common::design::*;
use common::editor::*;
use common::parity::*;

// ---- the canvas -------------------------------------------------------------------------------------------------------------

#[test]
fn a_click_selects_a_box_and_a_change_of_an_agent_is_drawn_at_once_with_no_reload() {
    let mut rt = live();
    assert!(selection(&rt).is_empty());
    assert!(element(&rt, "selection").is_none(), "no selection box yet");
    click_world(&mut rt, (60.0, 45.0));
    assert_eq!(selection(&rt), ["r1"]);
    assert!(
        element(&rt, "selection").is_some(),
        "the canvas draws the selection"
    );
    assert_eq!(
        pressed(&rt, "layer-r1"),
        None,
        "a row is a button and not a toggle"
    );

    // An agent changes the fill of the box: the box shows it (the painter reads the file) and nothing reloaded.
    let before = rt.state.app().scene_epoch();
    act(
        &mut rt,
        vec![from_another_actor(
            1,
            command(json!({"type": "updateNode", "id": "r1", "patch": {"fill": "#00ff00"}})),
        )],
    );
    assert_eq!(field(&rt, "r1", "fill"), json!("#00ff00"));
    assert!(
        rt.state.app().scene_epoch() > before,
        "the scene was built again for it"
    );
    assert_eq!(
        selection(&rt),
        ["r1"],
        "the selection stayed: it was not a reload"
    );
    assert_eq!(
        rt.state.app().state().connection,
        meldframe_app::Connection::Live,
        "and the connection is as it was"
    );
}

#[test]
fn dragging_a_box_moves_it_by_what_the_pointer_moved_and_one_undo_takes_it_back() {
    let mut rt = live();
    let sent = ops(&rt).len();
    drag(&mut rt, (60.0, 45.0), (140.0, 85.0));
    let n = node(&rt, "r1").expect("the box");
    near(n.x, 10.5 + 80.0, 0.001, "moved x");
    near(n.y, 20.0 + 40.0, 0.001, "moved y");
    near(
        (n.x - 10.5) / (n.y - 20.0),
        2.0,
        0.001,
        "the proportion of the pointer (80 by 40)",
    );
    assert_eq!(ops(&rt).len(), sent + 1, "one op for the whole drag");
    undo_key(&mut rt);
    let n = node(&rt, "r1").expect("the box");
    assert_eq!((n.x, n.y), (10.5, 20.0), "one undo");
}

#[test]
fn a_north_west_handle_resizes_the_origin_and_the_size_together_and_one_undo_restores_both() {
    let mut rt = live();
    select(&mut rt, &["r2"]);
    let sent = ops(&rt).len();
    // The handle is at the corner of the selection: x 200, y 20.
    drag(&mut rt, (200.0, 20.0), (230.0, 40.0));
    let n = node(&rt, "r2").expect("the twin");
    assert_eq!((n.x, n.y, n.w, n.h), (230.0, 40.0, 70.0, 30.0));
    // From the top-left handle the origin and the size move by the same distance.
    near(n.x - 200.0, 100.0 - n.w, 0.001, "x and w move together");
    near(n.y - 20.0, 50.0 - n.h, 0.001, "y and h move together");
    assert_eq!(
        ops(&rt).len(),
        sent + 1,
        "one op: origin and size are one change"
    );
    undo_key(&mut rt);
    let n = node(&rt, "r2").expect("the twin");
    assert_eq!(
        (n.x, n.y, n.w, n.h),
        (200.0, 20.0, 100.0, 50.0),
        "one undo restores all four"
    );
}

#[test]
fn r_then_a_dragged_box_makes_one_rectangle_in_the_frame_of_that_size_and_one_undo_removes_it() {
    let mut rt = live();
    let known = ids(&rt);
    press(&mut rt, Key::Text("r".into()));
    assert_eq!(tool(&rt), Tool::Rectangle);
    drag(&mut rt, (400.0, 300.0), (480.0, 350.0));
    let new = made(&rt, &known);
    assert_eq!(new.len(), 1, "one node");
    let n = &new[0];
    assert_eq!(n.kind, NodeKind::Rect);
    assert_eq!(n.parent_id.as_deref(), Some("root"), "in the frame");
    assert_eq!((n.w, n.h), (80.0, 50.0));
    assert_eq!(tool(&rt), Tool::Select, "the tool goes back to select");
    undo_key(&mut rt);
    assert_eq!(ids(&rt), known, "one undo removes it");
}

#[test]
fn delete_removes_a_selected_small_node_and_undo_brings_it_back() {
    let mut rt = live();
    click_world(&mut rt, (60.0, 45.0));
    assert_eq!(selection(&rt), ["r1"]);
    press(&mut rt, Key::Delete);
    assert!(node(&rt, "r1").is_none(), "deleted");
    assert!(
        element(&rt, "layer-r1").is_none(),
        "and gone from the Layers panel"
    );
    undo_key(&mut rt);
    assert!(node(&rt, "r1").is_some(), "back");
    assert!(element(&rt, "layer-r1").is_some());
}

// ---- the cards ---------------------------------------------------------------------------------------------------------------

#[test]
fn a_row_of_the_layers_panel_selects_and_the_properties_panel_shows_the_node() {
    let mut rt = live();
    for id in ["root", "r2", "t1"] {
        assert!(
            element(&rt, &format!("layer-{id}")).is_some(),
            "{id} is listed"
        );
    }
    click(&mut rt, "layer-r2");
    assert_eq!(selection(&rt), ["r2"]);
    assert_eq!(
        shown(&rt, "prop-name"),
        "Twin",
        "the Properties panel shows it"
    );
    click(&mut rt, "layer-root");
    assert_eq!(shown(&rt, "prop-name"), "Page");
}

#[test]
fn a_frame_is_renamed_in_one_op_a_text_that_is_no_colour_is_put_back_and_the_opacity_is_typed_in_percent()
 {
    let mut rt = live();
    click(&mut rt, "layer-root");
    // Renaming is one op, and the undo of the bar's button takes it back (a field keeps Control and Z for its own text).
    let sent = ops(&rt).len();
    enter(&mut rt, "prop-name", "Renamed");
    press(&mut rt, Key::Enter);
    assert_eq!(field(&rt, "root", "name"), json!("Renamed"));
    assert_eq!(ops(&rt).len(), sent + 1);
    click(&mut rt, "undo");
    assert_eq!(field(&rt, "root", "name"), json!("Page"));

    // A text that is no colour is put back, and nothing is sent.
    let sent = ops(&rt).len();
    let was = shown(&rt, "prop-fill");
    enter(&mut rt, "prop-fill", "not-a-colour");
    press(&mut rt, Key::Enter);
    assert_eq!(
        shown(&rt, "prop-fill"),
        was,
        "the field shows the file's colour again"
    );
    assert_eq!(field(&rt, "root", "fill"), json!("#12ab34"));
    assert_eq!(ops(&rt).len(), sent, "no op");

    // Opacity: 40 is 0.4 in the file; 140 is put back as 40; one undo takes the 0.4 back.
    enter(&mut rt, "prop-opacity", "40");
    press(&mut rt, Key::Enter);
    assert_eq!(field(&rt, "root", "opacity"), json!(0.4));
    let sent = ops(&rt).len();
    enter(&mut rt, "prop-opacity", "140");
    press(&mut rt, Key::Enter);
    assert_eq!(shown(&rt, "prop-opacity"), "40", "put back");
    assert_eq!(ops(&rt).len(), sent, "no op for 140");
    click(&mut rt, "undo");
    assert_eq!(field(&rt, "root", "opacity"), json!(1.0));
}

#[test]
fn a_tool_button_sets_the_tool_and_the_select_button_sets_it_back() {
    let mut rt = live();
    click(&mut rt, "tool-rectangle");
    assert_eq!(tool(&rt), Tool::Rectangle);
    assert_eq!(pressed(&rt, "tool-rectangle"), Some(true));
    click(&mut rt, "tool-select");
    assert_eq!(tool(&rt), Tool::Select);
    assert_eq!(pressed(&rt, "tool-select"), Some(true));
}
