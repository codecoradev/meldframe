//! The interaction on a laid-out canvas through the editor root's window (E8.3.12, the Rune counterpart of
//! `packages/web-e2e/scripts/layout-interaction-e2e.mjs`): with the layout off a drag moves x and y; "Auto layout on canvas" is turned
//! on with the command palette; then a drop above a sibling reorders and shows the insertion line, a drop on the page reparents, a
//! handle on a hug frame fixes that axis, a north-west handle keeps the drawn origin, an arrow key along the flow moves one place, two
//! children move as one block, a child dragged with a free node goes to the slot while the other moves, and the x and y fields of a
//! flow child are locked. Every gesture is made with the pointer and the keys of the window, through the camera, and read back from
//! the app layer's file; one undo (the keys of the page) takes each back. The app layer's own rules are `meldframe-app`'s
//! `layout_*.rs`. Headless on Linux with the real app layer: no server, no GPU, no macOS window, and the app layer's stub text
//! measurer (the web page measures with Pixi's).

use meldframe_app::Action;
use meldframe_desktop::editor::Root;
use meldframe_desktop::headless;
use meldframe_protocol::Node;
use rune::{Key, KeyEvent, Mods, PhysicalKeyCode};
use serde_json::{Value, json};

#[allow(dead_code)]
mod common;
use common::design::*;
use common::parity::*;

const SIZE: (f32, f32) = (1440.0, 900.0);

/// A column at (100, 100) with padding 20 and gap 10, three 200 by 60 children (their stored x and y are seeds that the layout
/// ignores) and, to its right, a hug frame with a text.
fn file() -> Vec<Node> {
    let kid = |id: &str, y: u32, pos: &str| {
        json!({"id": id, "name": id, "type": "rect", "parentId": "col", "pos": pos, "x": 20, "y": y, "w": 200, "h": 60, "fill": "#e5484d"})
    };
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
fn window(layout: bool) -> Rt {
    let mut rt = headless::runtime_of(Root::Editor, SIZE, move || {
        let mut s = state_of(file(), Vec::new());
        s.set_layout_on_canvas(layout);
        s
    });
    settle(&mut rt);
    rt
}

fn drawn(rt: &Rt, id: &str) -> (f64, f64, f64, f64) {
    let r = rt.state.app().world_rect(id).expect("the node is drawn");
    (r.x, r.y, r.w, r.h)
}

/// The centre of the box the canvas draws for `id`, in world points.
fn centre(rt: &Rt, id: &str) -> (f64, f64) {
    let (x, y, w, h) = drawn(rt, id);
    (x + w / 2.0, y + h / 2.0)
}

/// The children of `parent` in the order of the flow (`pos`, then id), which is the order the layout draws them in.
fn flow(rt: &Rt, parent: &str) -> Vec<String> {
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

fn stored(rt: &Rt, id: &str) -> (f64, f64) {
    let n = node(rt, id).expect("the node");
    (n.x, n.y)
}

fn field(rt: &Rt, id: &str, name: &str) -> Value {
    serde_json::to_value(node(rt, id).expect("the node")).expect("data")[name].clone()
}

#[track_caller]
fn near(a: f64, b: f64, tol: f64, what: &str) {
    assert!((a - b).abs() <= tol, "{what}: {a} is not within {tol} of {b}");
}

fn select(rt: &mut Rt, ids: &[&str]) {
    act(
        rt,
        vec![Action::Select {
            ids: ids.iter().map(|s| (*s).to_owned()).collect(),
        }],
    );
}

/// A drag with the pointer down at a window point, moved to another and held: `during` looks at the window while the pointer is down,
/// and the pointer is released after it (so a failed check does not leave a gesture open).
fn hold_window(rt: &mut Rt, from: (f32, f32), to: (f32, f32), during: impl FnOnce(&Rt)) {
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
fn hold(rt: &mut Rt, from: (f64, f64), to: (f64, f64), during: impl FnOnce(&Rt)) {
    let (a, b) = (on_window(rt, from), on_window(rt, to));
    hold_window(rt, a, b, during);
}

/// The middle of the element keyed `key`, as a window point.
fn middle(rt: &Rt, key: &str) -> (f32, f32) {
    let r = must(rt, key).rect;
    (r[0] + r[2] / 2.0, r[1] + r[3] / 2.0)
}

fn control() -> Mods {
    Mods {
        cmd: true,
        ctrl: true,
        ..Mods::default()
    }
}

/// "Auto layout on canvas" the way a person turns it on or off: Control and K, the words, Return. Says what the palette showed for it.
fn toggle_layout(rt: &mut Rt) -> String {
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

fn locked(rt: &Rt, field: &str) -> bool {
    !input(rt, field).focusable
}

/// Whether the choice keyed `key` of a segmented control is the one chosen (a radio that is checked).
fn chosen(rt: &Rt, key: &str) -> bool {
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

#[test]
fn with_the_layout_off_a_drag_of_a_child_moves_its_x_and_y_by_the_drag_and_one_undo_takes_it_back() {
    let mut rt = window(false);
    assert!(!rt.state.app().layout_on_canvas());
    let start = stored(&rt, "b");
    // The child is drawn where its stored position says: the frame at 100 plus the stored y of 120.
    near(drawn(&rt, "b").1, 100.0 + 120.0, 0.01, "drawn at the stored y");
    let c = centre(&rt, "b");
    drag(&mut rt, c, (c.0 + 30.0, c.1 + 20.0));
    let moved = stored(&rt, "b");
    near(moved.0 - start.0, 30.0, 0.01, "moved x");
    near(moved.1 - start.1, 20.0, 0.01, "moved y");
    assert_eq!(
        node(&rt, "b").and_then(|n| n.parent_id),
        Some("col".into()),
        "still in the frame"
    );
    assert_eq!(flow(&rt, "col"), ["a", "b", "c"], "the order did not change");
    undo_key(&mut rt);
    assert_eq!(stored(&rt, "b"), start);
}

#[test]
fn the_palette_turns_the_layout_on_and_off_the_canvas_draws_the_flow_and_the_x_and_y_fields_are_locked_and_say_why() {
    let mut rt = window(false);
    select(&mut rt, &["a"]);
    // Off: the fields are the stored ones and nothing says otherwise.
    assert!(!locked(&rt, "prop-x") && !locked(&rt, "prop-y"));
    assert!(element(&rt, "prop-position-note").is_none());

    let said = toggle_layout(&mut rt);
    assert!(
        said.contains("Auto layout on canvas") && said.contains("Off: choose to turn on"),
        "the palette says it is off: {said}"
    );
    assert!(rt.state.app().layout_on_canvas(), "the switch is on");
    near(
        drawn(&rt, "b").1 - drawn(&rt, "a").1,
        70.0,
        0.01,
        "the flow: 60 and the gap of 10",
    );
    assert!(locked(&rt, "prop-x"), "x is locked");
    assert!(locked(&rt, "prop-y"), "y is locked");
    assert!(!locked(&rt, "prop-w"), "the width is not");
    let note = must(&rt, "prop-position-note");
    assert!(
        note.text
            .as_deref()
            .is_some_and(|t| t.to_lowercase().contains("auto layout")),
        "the note names the cause: {:?}",
        note.text
    );
    // The fields show where the child is drawn: the frame at 100 plus the padding of 20, in the frame's own space.
    assert_eq!(shown(&rt, "prop-y"), "20");
    // A frame on the page keeps its fields.
    select(&mut rt, &["col"]);
    assert!(!locked(&rt, "prop-x"));
    assert!(element(&rt, "prop-position-note").is_none());

    // And off again: the children are drawn where they are stored and the fields are open.
    let said = toggle_layout(&mut rt);
    assert!(said.contains("On: choose to turn off"), "the palette says it is on: {said}");
    assert!(!rt.state.app().layout_on_canvas());
    near(drawn(&rt, "b").1 - 100.0, 120.0, 0.01, "the stored boxes are drawn again");
    select(&mut rt, &["a"]);
    assert!(!locked(&rt, "prop-x"));
    assert!(element(&rt, "prop-position-note").is_none());
}

#[test]
fn dragging_the_middle_child_above_the_first_reorders_the_line_shows_the_stored_x_and_y_stay_and_one_undo_restores_it() {
    let mut rt = window(true);
    let before = stored(&rt, "b");
    let first = drawn(&rt, "a");
    // Inside the frame, above the middle of the first child.
    let target = (centre(&rt, "a").0, first.1 + 8.0);
    assert!(element(&rt, "insertion").is_none(), "no line before the drag");
    let grab = centre(&rt, "b");
    hold(&mut rt, grab, target, |rt| {
        let line = must(rt, "insertion").rect;
        assert!(line[2] >= 190.0, "the line is as wide as the neighbour: {line:?}");
        assert!(line[3] <= 6.0, "and thin: {line:?}");
        let top = rt.state.app().world_rect("a").expect("a").y as f32;
        assert!(
            line[1] <= top && line[1] >= top - 20.0,
            "at the top edge of the first child: {line:?} against {top}"
        );
        assert_eq!(flow(rt, "col"), ["a", "b", "c"], "nothing is written while the pointer is down");
    });
    assert_eq!(flow(&rt, "col"), ["b", "a", "c"]);
    assert_eq!(stored(&rt, "b"), before, "the stored x and y of the child are left alone");
    assert!(
        drawn(&rt, "b").1 < drawn(&rt, "a").1 && drawn(&rt, "a").1 < drawn(&rt, "c").1,
        "the drawn order follows"
    );
    assert!(element(&rt, "insertion").is_none(), "the line is gone after the drop");
    undo_key(&mut rt);
    assert_eq!(flow(&rt, "col"), ["a", "b", "c"]);
    assert!(drawn(&rt, "a").1 < drawn(&rt, "b").1);
}

#[test]
fn dragging_a_child_out_of_the_frame_onto_the_page_reparents_it_where_it_was_let_go_and_one_undo_puts_it_back() {
    let mut rt = window(true);
    let was = drawn(&rt, "c");
    let from = centre(&rt, "c");
    // The empty page to the right of the frame and below the hug frame.
    let target = (from.0 + 240.0, from.1 + 30.0);
    drag(&mut rt, from, target);
    assert_eq!(node(&rt, "c").and_then(|n| n.parent_id), None, "it is on the page now");
    // The node keeps the place it was drawn at plus the drag, in the space of the page.
    let out = stored(&rt, "c");
    near(out.0 - was.0, 240.0, 0.5, "x: where it was drawn, plus the drag");
    near(out.1 - was.1, 30.0, 0.5, "y: where it was drawn, plus the drag");
    assert_eq!(flow(&rt, "col"), ["a", "b"]);
    near(drawn(&rt, "c").0 - was.0, 240.0, 0.5, "drawn where it was dropped");
    undo_key(&mut rt);
    assert_eq!(node(&rt, "c").and_then(|n| n.parent_id), Some("col".into()));
    assert_eq!(stored(&rt, "c"), (20.0, 240.0), "its stored position is as it was");
    assert_eq!(flow(&rt, "col"), ["a", "b", "c"]);
}

#[test]
fn a_handle_on_a_hug_frame_makes_that_axis_fixed_and_leaves_the_other_one_hug_and_one_undo_restores_both() {
    let mut rt = window(true);
    // The padding of the frame, not its text, which a click in the middle would pick.
    click_world(&mut rt, (455.0, 105.0));
    assert_eq!(rt.state.app().state().selection, ["hug"]);
    assert_eq!(shown(&rt, "prop-name"), "Hug");
    assert!(chosen(&rt, "prop-sw-hug") && chosen(&rt, "prop-sh-hug"), "both axes hug");
    let width = drawn(&rt, "hug").2;
    let h = middle(&rt, "handle-e");
    hold_window(&mut rt, h, (h.0 + 40.0, h.1), |_| {});
    assert_eq!(field(&rt, "hug", "sw"), "fixed");
    assert_eq!(field(&rt, "hug", "sh"), "hug", "the height was not touched");
    near(
        field(&rt, "hug", "w").as_f64().expect("a width"),
        width + 40.0,
        0.5,
        "the width is the drawn width plus the drag",
    );
    assert!(chosen(&rt, "prop-sw-fixed") && chosen(&rt, "prop-sh-hug"), "the panel says fixed width and hug height");
    undo_key(&mut rt);
    assert_eq!(field(&rt, "hug", "sw"), "hug");
    assert_eq!(field(&rt, "hug", "sh"), "hug");
}

#[test]
fn a_north_west_handle_on_a_child_of_the_flow_keeps_the_drawn_origin_while_the_pointer_is_down_and_after_the_release() {
    let mut rt = window(true);
    let before = drawn(&rt, "b");
    let start = (stored(&rt, "b"), field(&rt, "b", "w"), field(&rt, "b", "h"));
    let at = centre(&rt, "b");
    click_world(&mut rt, at);
    assert_eq!(rt.state.app().state().selection, ["b"]);
    // The pointer goes up and left, which would move the origin if the preview followed it. The app layer says the position is the
    // layout's, so the preview only grows the box to the right and down.
    let h = middle(&rt, "handle-nw");
    hold_window(&mut rt, h, (h.0 - 24.0, h.1 - 12.0), |rt| {
        let held = must(rt, "resize").rect;
        let host = must(rt, "canvas-host").rect;
        near((held[0] - host[0]) as f64, before.0, 0.5, "the left edge while the pointer is down");
        near((held[1] - host[1]) as f64, before.1, 0.5, "the top edge while the pointer is down");
        near(held[2] as f64 - before.2, 24.0, 0.5, "the box is wider by the drag");
        near(held[3] as f64 - before.3, 12.0, 0.5, "and taller by the drag");
    });
    let done = (field(&rt, "b", "w").as_f64().expect("w"), field(&rt, "b", "h").as_f64().expect("h"));
    near(done.0 - start.1.as_f64().expect("w"), 24.0, 0.5, "the width grew by the drag");
    near(done.1 - start.2.as_f64().expect("h"), 12.0, 0.5, "the height grew by the drag");
    assert_eq!(stored(&rt, "b"), start.0, "the stored x and y are left alone");
    let after = drawn(&rt, "b");
    near(after.0, before.0, 0.5, "the box is where the flow puts it: x");
    near(after.1, before.1, 0.5, "and y");
    undo_key(&mut rt);
    assert_eq!(field(&rt, "b", "w"), start.1);
}

#[test]
fn an_arrow_key_along_the_flow_moves_the_selected_child_one_place_the_key_across_it_does_nothing_one_undo_each() {
    let mut rt = window(true);
    let start = stored(&rt, "b");
    let at = centre(&rt, "b");
    click_world(&mut rt, at);
    assert_eq!(rt.state.app().state().selection, ["b"]);
    // Across the column.
    press(&mut rt, Key::Left);
    press(&mut rt, Key::Right);
    assert_eq!(flow(&rt, "col"), ["a", "b", "c"], "the keys across the column do nothing");
    press(&mut rt, Key::Up);
    assert_eq!(flow(&rt, "col"), ["b", "a", "c"]);
    assert!(drawn(&rt, "b").1 < drawn(&rt, "a").1, "drawn first");
    // Already first: nothing happens. Then two places down.
    press(&mut rt, Key::Up);
    assert_eq!(flow(&rt, "col"), ["b", "a", "c"]);
    press(&mut rt, Key::Down);
    press(&mut rt, Key::Down);
    assert_eq!(flow(&rt, "col"), ["a", "c", "b"]);
    assert_eq!(stored(&rt, "b"), start, "the stored x and y are left alone");
    undo_key(&mut rt);
    assert_eq!(flow(&rt, "col"), ["a", "b", "c"], "one undo is one key");
    undo_key(&mut rt);
    undo_key(&mut rt);
    assert_eq!(flow(&rt, "col"), ["a", "b", "c"], "back as it was");
}

#[test]
fn two_selected_children_dragged_below_the_third_move_as_one_block_in_order_with_no_stored_position_written_one_undo() {
    let mut rt = window(true);
    let before = (stored(&rt, "a"), stored(&rt, "b"));
    // The selection is made with the action: the Shift click that adds a node is not made through the window here.
    select(&mut rt, &["a", "b"]);
    let from = centre(&rt, "a");
    let last = drawn(&rt, "c");
    // Inside the frame, past the middle of the third child.
    let target = (from.0, last.1 + last.3 - 4.0);
    hold(&mut rt, from, target, |rt| {
        let line = must(rt, "insertion").rect;
        assert!(line[2] >= 190.0, "the insertion line shows below the third child: {line:?}");
        let bottom = (last.1 + last.3) as f32;
        assert!(
            line[1] >= bottom - 2.0 && line[1] <= bottom + 12.0,
            "at its lower edge: {line:?}"
        );
    });
    assert_eq!(flow(&rt, "col"), ["c", "a", "b"]);
    assert_eq!(
        (stored(&rt, "a"), stored(&rt, "b")),
        before,
        "no stored position of a flow child is written"
    );
    assert!(
        drawn(&rt, "c").1 < drawn(&rt, "a").1 && drawn(&rt, "a").1 < drawn(&rt, "b").1,
        "drawn in that order"
    );
    undo_key(&mut rt);
    assert_eq!(flow(&rt, "col"), ["a", "b", "c"], "one undo");
}

#[test]
fn a_child_dragged_with_a_node_that_is_not_in_a_flow_goes_to_the_slot_and_the_other_moves_by_the_drag() {
    let mut rt = window(true);
    let start = stored(&rt, "hug");
    let was = stored(&rt, "a");
    // The frame is not a child of the column: it moves by the drag while the child goes to the slot below the last one.
    select(&mut rt, &["a", "hug"]);
    let from = centre(&rt, "a");
    let last = drawn(&rt, "c");
    let target = (from.0, last.1 + last.3 - 4.0);
    drag(&mut rt, from, target);
    assert_eq!(flow(&rt, "col"), ["b", "c", "a"], "the child moved in the flow");
    let moved = stored(&rt, "hug");
    near(moved.0 - start.0, target.0 - from.0, 0.5, "x moved by the drag");
    near(moved.1 - start.1, target.1 - from.1, 0.5, "y moved by the drag");
    assert_eq!(stored(&rt, "a"), was, "the flow child keeps its stored x and y");
    undo_key(&mut rt);
    assert_eq!(stored(&rt, "hug"), start, "one undo for both: the frame is back");
    assert_eq!(flow(&rt, "col"), ["a", "b", "c"], "and so is the order");
}

#[test]
fn known_gap_the_shell_never_turns_the_layout_on_by_itself_and_remembers_no_choice() {
    // The web page starts laid out (the default is on), remembers the switch in the browser, and `?canvaslayout=0` or `1` forces it for
    // a page. The Rune shell has none of that: the app layer's flag is off until a host sets it, nothing in `apps/desktop` or
    // `apps/web-rune` calls `set_layout_on_canvas` outside tests, and a window made again, as a reload makes it, starts with it off
    // whatever the person chose before. This test fails when the shell starts to decide: then the helper and the row change.
    let mut first = window_default();
    assert!(
        !first.state.app().layout_on_canvas(),
        "a shell that decides nothing starts with the flag off"
    );
    toggle_layout(&mut first);
    assert!(first.state.app().layout_on_canvas(), "the person turned it on");
    let second = window_default();
    assert!(
        !second.state.app().layout_on_canvas(),
        "a window made again does not keep the choice"
    );
}

/// The window as the shell makes it: no host decision about the layout.
fn window_default() -> Rt {
    let mut rt = headless::runtime_of(Root::Editor, SIZE, || state_of(file(), Vec::new()));
    settle(&mut rt);
    rt
}
