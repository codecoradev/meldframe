//! The interaction on a laid-out canvas through the editor root's window, the second half (E8.3.12, the Rune counterpart of
//! `packages/web-e2e/scripts/layout-interaction-e2e.mjs`): a north-west handle keeps the drawn origin, an arrow key along the flow
//! moves one place, two children move as one block, a child dragged with a free node goes to the slot while the other moves, and the
//! choice of the layout is not remembered. The first half is `parity_layout_interaction.rs`. Headless on Linux with the real app
//! layer: no server, no GPU, no macOS window, and the app layer's stub text measurer.

use meldframe_desktop::editor::Root;
use meldframe_desktop::headless;
use rune::Key;

#[allow(dead_code)]
mod common;
use common::design::*;
use common::layout::*;
use common::parity::*;

#[test]
fn a_north_west_handle_on_a_child_of_the_flow_keeps_the_drawn_origin_while_the_pointer_is_down_and_after_the_release()
 {
    let mut rt = laid(true);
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
        near(
            (held[0] - host[0]) as f64,
            before.0,
            0.5,
            "the left edge while the pointer is down",
        );
        near(
            (held[1] - host[1]) as f64,
            before.1,
            0.5,
            "the top edge while the pointer is down",
        );
        near(
            held[2] as f64 - before.2,
            24.0,
            0.5,
            "the box is wider by the drag",
        );
        near(
            held[3] as f64 - before.3,
            12.0,
            0.5,
            "and taller by the drag",
        );
    });
    let done = (
        field(&rt, "b", "w").as_f64().expect("w"),
        field(&rt, "b", "h").as_f64().expect("h"),
    );
    near(
        done.0 - start.1.as_f64().expect("w"),
        24.0,
        0.5,
        "the width grew by the drag",
    );
    near(
        done.1 - start.2.as_f64().expect("h"),
        12.0,
        0.5,
        "the height grew by the drag",
    );
    assert_eq!(
        stored(&rt, "b"),
        start.0,
        "the stored x and y are left alone"
    );
    let after = drawn(&rt, "b");
    near(
        after.0,
        before.0,
        0.5,
        "the box is where the flow puts it: x",
    );
    near(after.1, before.1, 0.5, "and y");
    undo_key(&mut rt);
    assert_eq!(field(&rt, "b", "w"), start.1);
}

#[test]
fn an_arrow_key_along_the_flow_moves_the_selected_child_one_place_the_key_across_it_does_nothing_one_undo_each()
 {
    let mut rt = laid(true);
    let start = stored(&rt, "b");
    let at = centre(&rt, "b");
    click_world(&mut rt, at);
    assert_eq!(rt.state.app().state().selection, ["b"]);
    // Across the column.
    press(&mut rt, Key::Left);
    press(&mut rt, Key::Right);
    assert_eq!(
        flow(&rt, "col"),
        ["a", "b", "c"],
        "the keys across the column do nothing"
    );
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
fn two_selected_children_dragged_below_the_third_move_as_one_block_in_order_with_no_stored_position_written_one_undo()
 {
    let mut rt = laid(true);
    let before = (stored(&rt, "a"), stored(&rt, "b"));
    // The selection is made with the action: the Shift click that adds a node is not made through the window here.
    select(&mut rt, &["a", "b"]);
    let from = centre(&rt, "a");
    let last = drawn(&rt, "c");
    // Inside the frame, past the middle of the third child.
    let target = (from.0, last.1 + last.3 - 4.0);
    hold(&mut rt, from, target, |rt| {
        let line = must(rt, "insertion").rect;
        assert!(
            line[2] >= 190.0,
            "the insertion line shows below the third child: {line:?}"
        );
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
fn a_child_dragged_with_a_node_that_is_not_in_a_flow_goes_to_the_slot_and_the_other_moves_by_the_drag()
 {
    let mut rt = laid(true);
    let start = stored(&rt, "hug");
    let was = stored(&rt, "a");
    // The frame is not a child of the column: it moves by the drag while the child goes to the slot below the last one.
    select(&mut rt, &["a", "hug"]);
    let from = centre(&rt, "a");
    let last = drawn(&rt, "c");
    let target = (from.0, last.1 + last.3 - 4.0);
    drag(&mut rt, from, target);
    assert_eq!(
        flow(&rt, "col"),
        ["b", "c", "a"],
        "the child moved in the flow"
    );
    let moved = stored(&rt, "hug");
    near(
        moved.0 - start.0,
        target.0 - from.0,
        0.5,
        "x moved by the drag",
    );
    near(
        moved.1 - start.1,
        target.1 - from.1,
        0.5,
        "y moved by the drag",
    );
    assert_eq!(
        stored(&rt, "a"),
        was,
        "the flow child keeps its stored x and y"
    );
    undo_key(&mut rt);
    assert_eq!(
        stored(&rt, "hug"),
        start,
        "one undo for both: the frame is back"
    );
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
    assert!(
        first.state.app().layout_on_canvas(),
        "the person turned it on"
    );
    let second = window_default();
    assert!(
        !second.state.app().layout_on_canvas(),
        "a window made again does not keep the choice"
    );
}

/// The window as the shell makes it: no host decision about the layout.
fn window_default() -> Rt {
    let mut rt = headless::runtime_of(Root::Editor, SIZE, || {
        state_of(common::layout::file(), Vec::new())
    });
    settle(&mut rt);
    rt
}
