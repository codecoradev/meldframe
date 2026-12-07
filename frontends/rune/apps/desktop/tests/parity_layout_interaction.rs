//! The interaction on a laid-out canvas through the editor root's window, the first half (E8.3.12, the Rune counterpart of
//! `packages/web-e2e/scripts/layout-interaction-e2e.mjs`): with the layout off a drag moves x and y; "Auto layout on canvas" is turned
//! on with the command palette; then a drop above a sibling reorders and shows the insertion line, a drop on the page reparents, and
//! a handle on a hug frame fixes that axis. Every gesture is made with the pointer and the keys of the window, through the camera, and
//! read back from the app layer's file; one undo (the keys of the page) takes each back. The north-west handle, the arrow keys, the
//! block of two children, the free node and the remembered choice are `parity_layout_gestures.rs`. The app layer's own rules are
//! `meldframe-app`'s `layout_*.rs`. Headless on Linux with the real app layer: no server, no GPU, no macOS window, and the app
//! layer's stub text measurer (the web page measures with Pixi's).

#[allow(dead_code)]
mod common;
use common::design::*;
use common::layout::*;
use common::parity::*;

#[test]
fn with_the_layout_off_a_drag_of_a_child_moves_its_x_and_y_by_the_drag_and_one_undo_takes_it_back()
{
    let mut rt = laid(false);
    assert!(!rt.state.app().layout_on_canvas());
    let start = stored(&rt, "b");
    // The child is drawn where its stored position says: the frame at 100 plus the stored y of 120.
    near(
        drawn(&rt, "b").1,
        100.0 + 120.0,
        0.01,
        "drawn at the stored y",
    );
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
    assert_eq!(
        flow(&rt, "col"),
        ["a", "b", "c"],
        "the order did not change"
    );
    undo_key(&mut rt);
    assert_eq!(stored(&rt, "b"), start);
}

#[test]
fn the_palette_turns_the_layout_on_and_off_the_canvas_draws_the_flow_and_the_x_and_y_fields_are_locked_and_say_why()
 {
    let mut rt = laid(false);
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
    assert!(
        said.contains("On: choose to turn off"),
        "the palette says it is on: {said}"
    );
    assert!(!rt.state.app().layout_on_canvas());
    near(
        drawn(&rt, "b").1 - 100.0,
        120.0,
        0.01,
        "the stored boxes are drawn again",
    );
    select(&mut rt, &["a"]);
    assert!(!locked(&rt, "prop-x"));
    assert!(element(&rt, "prop-position-note").is_none());
}

#[test]
fn dragging_the_middle_child_above_the_first_reorders_the_line_shows_the_stored_x_and_y_stay_and_one_undo_restores_it()
 {
    let mut rt = laid(true);
    let before = stored(&rt, "b");
    let first = drawn(&rt, "a");
    // Inside the frame, above the middle of the first child.
    let target = (centre(&rt, "a").0, first.1 + 8.0);
    assert!(
        element(&rt, "insertion").is_none(),
        "no line before the drag"
    );
    let grab = centre(&rt, "b");
    hold(&mut rt, grab, target, |rt| {
        let line = must(rt, "insertion").rect;
        assert!(
            line[2] >= 190.0,
            "the line is as wide as the neighbour: {line:?}"
        );
        assert!(line[3] <= 6.0, "and thin: {line:?}");
        let top = rt.state.app().world_rect("a").expect("a").y as f32;
        assert!(
            line[1] <= top && line[1] >= top - 20.0,
            "at the top edge of the first child: {line:?} against {top}"
        );
        assert_eq!(
            flow(rt, "col"),
            ["a", "b", "c"],
            "nothing is written while the pointer is down"
        );
    });
    assert_eq!(flow(&rt, "col"), ["b", "a", "c"]);
    assert_eq!(
        stored(&rt, "b"),
        before,
        "the stored x and y of the child are left alone"
    );
    assert!(
        drawn(&rt, "b").1 < drawn(&rt, "a").1 && drawn(&rt, "a").1 < drawn(&rt, "c").1,
        "the drawn order follows"
    );
    assert!(
        element(&rt, "insertion").is_none(),
        "the line is gone after the drop"
    );
    undo_key(&mut rt);
    assert_eq!(flow(&rt, "col"), ["a", "b", "c"]);
    assert!(drawn(&rt, "a").1 < drawn(&rt, "b").1);
}

#[test]
fn dragging_a_child_out_of_the_frame_onto_the_page_reparents_it_where_it_was_let_go_and_one_undo_puts_it_back()
 {
    let mut rt = laid(true);
    let was = drawn(&rt, "c");
    let from = centre(&rt, "c");
    // The empty page to the right of the frame and below the hug frame.
    let target = (from.0 + 240.0, from.1 + 30.0);
    drag(&mut rt, from, target);
    assert_eq!(
        node(&rt, "c").and_then(|n| n.parent_id),
        None,
        "it is on the page now"
    );
    // The node keeps the place it was drawn at plus the drag, in the space of the page.
    let out = stored(&rt, "c");
    near(
        out.0 - was.0,
        240.0,
        0.5,
        "x: where it was drawn, plus the drag",
    );
    near(
        out.1 - was.1,
        30.0,
        0.5,
        "y: where it was drawn, plus the drag",
    );
    assert_eq!(flow(&rt, "col"), ["a", "b"]);
    near(
        drawn(&rt, "c").0 - was.0,
        240.0,
        0.5,
        "drawn where it was dropped",
    );
    undo_key(&mut rt);
    assert_eq!(node(&rt, "c").and_then(|n| n.parent_id), Some("col".into()));
    assert_eq!(
        stored(&rt, "c"),
        (20.0, 240.0),
        "its stored position is as it was"
    );
    assert_eq!(flow(&rt, "col"), ["a", "b", "c"]);
}

#[test]
fn a_handle_on_a_hug_frame_makes_that_axis_fixed_and_leaves_the_other_one_hug_and_one_undo_restores_both()
 {
    let mut rt = laid(true);
    // The padding of the frame, not its text, which a click in the middle would pick.
    click_world(&mut rt, (455.0, 105.0));
    assert_eq!(rt.state.app().state().selection, ["hug"]);
    assert_eq!(shown(&rt, "prop-name"), "Hug");
    assert!(
        chosen(&rt, "prop-sw-hug") && chosen(&rt, "prop-sh-hug"),
        "both axes hug"
    );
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
    assert!(
        chosen(&rt, "prop-sw-fixed") && chosen(&rt, "prop-sh-hug"),
        "the panel says fixed width and hug height"
    );
    undo_key(&mut rt);
    assert_eq!(field(&rt, "hug", "sw"), "hug");
    assert_eq!(field(&rt, "hug", "sh"), "hug");
}
