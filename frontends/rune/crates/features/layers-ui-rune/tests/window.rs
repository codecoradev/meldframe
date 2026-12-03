//! The Layers list draws the rows in view and a margin, not every row (E8.3.3, `docs/rune-web-budgets.md` section 5): the size of
//! its tree is the window's and not the file's, a scroll moves the window, and the selection, the keyboard, the accessibility tree
//! and a file that changes under the reader keep working with rows that are not drawn.

mod common;

use common::{
    SIZE, act, app_ids, element, flat, press, rect, scroll_by, settle, shown_ids, window,
};
use meldframe_app::{Action, Frame};
use meldframe_protocol::Command;
use meldframe_ui_rune::bound::size;

/// The elements of a panel over `n` nodes.
fn elements(n: usize) -> usize {
    window(flat(n)).elements().len()
}

#[test]
fn the_size_of_the_tree_is_the_windows_and_not_the_files() {
    let (small, five_thousand, twenty_thousand) =
        (elements(100), elements(5_000), elements(20_000));
    assert_eq!(
        five_thousand, twenty_thousand,
        "four times the nodes, the same tree"
    );
    assert!(small <= five_thousand, "{small} against {five_thousand}");
    // Five elements for each of 5,000 rows were 25,084 elements. The window is a viewport and its margins: a few tens of rows.
    assert!(
        twenty_thousand < 300,
        "{twenty_thousand} elements for 20,000 nodes"
    );
}

#[test]
fn the_rows_drawn_are_the_top_of_the_list_and_a_margin_and_a_scroll_moves_them() {
    let mut rt = window(flat(5_000));
    let all = app_ids(&rt);
    let top = shown_ids(&rt);
    assert!(
        top.len() >= 20 && top.len() < 200,
        "{} rows drawn",
        top.len()
    );
    assert_eq!(
        top,
        all[..top.len()],
        "the first rows, in the app layer's order"
    );
    scroll_by(&mut rt, 20_000.0);
    let moved = shown_ids(&rt);
    let at = all
        .iter()
        .position(|id| *id == moved[0])
        .expect("a row of the file");
    assert!(at > 100, "the window moved down to row {at}");
    assert_eq!(moved, all[at..at + moved.len()], "still a run of the list");
    assert!(
        element(&rt, "layer-n4999").is_none(),
        "the top row left the tree"
    );
}

#[test]
fn a_selection_made_on_the_canvas_far_down_scrolls_its_row_into_view() {
    let mut rt = window(flat(5_000));
    assert!(
        element(&rt, "pick-n1000").is_none(),
        "not drawn to begin with"
    );
    act(
        &mut rt,
        Action::Select {
            ids: vec!["n1000".into()],
        },
    );
    let pick = element(&rt, "pick-n1000").expect("the row is drawn once the list follows");
    assert!(
        pick.rect[1] >= 0.0 && pick.rect[1] + pick.rect[3] <= SIZE.1 + 0.01,
        "inside the window: {:?}",
        pick.rect
    );
    assert!(pick.item_selected);
    // And the one after it, back at the top.
    act(
        &mut rt,
        Action::Select {
            ids: vec!["n4999".into()],
        },
    );
    assert!(element(&rt, "pick-n4999").is_some());
    assert!(
        element(&rt, "pick-n1000").is_none(),
        "the window moved up again"
    );
}

#[test]
fn a_node_with_no_row_because_its_parent_is_folded_reveals_nothing_and_breaks_nothing() {
    let mut rt = window(common::nodes(common::FILE));
    press(&mut rt, "fold-f1");
    let before = shown_ids(&rt);
    act(
        &mut rt,
        Action::Select {
            ids: vec!["r1".into()],
        },
    );
    assert_eq!(shown_ids(&rt), before);
    assert_eq!(rt.state.app.state().selection, ["r1"]);
}

#[test]
fn a_press_on_a_row_of_a_long_list_selects_its_node() {
    let mut rt = window(flat(5_000));
    let id = shown_ids(&rt)[3].clone();
    press(&mut rt, &format!("pick-{id}"));
    assert_eq!(rt.state.app.state().selection, [id]);
}

#[test]
fn a_node_removed_by_another_actor_while_the_list_is_scrolled_leaves_a_whole_window() {
    let mut rt = window(flat(5_000));
    scroll_by(&mut rt, 60_000.0);
    let before = app_ids(&rt);
    let gone = shown_ids(&rt)[2].clone();
    rt.update(|s, _| {
        s.app.dispatch(Action::Frame {
            now_ms: 1,
            frame: Frame::Event {
                seq: 1,
                actor: "agent:claude".into(),
                key: None,
                command: Command::RemoveNode { id: gone.clone() },
            },
        });
    });
    settle(&mut rt);
    let after = app_ids(&rt);
    assert_eq!(after.len(), before.len() - 1);
    assert!(
        element(&rt, &format!("layer-{gone}")).is_none(),
        "its row is gone"
    );
    let shown = shown_ids(&rt);
    assert!(shown.len() >= 20, "{} rows drawn", shown.len());
    let at = after.iter().position(|id| *id == shown[0]).unwrap();
    assert_eq!(shown, after[at..at + shown.len()], "a run of the new list");
}

#[test]
fn a_file_that_shrinks_under_a_reader_far_down_shows_what_is_left_from_its_end() {
    let mut rt = window(flat(5_000));
    scroll_by(&mut rt, 100_000.0);
    let far = shown_ids(&rt);
    assert!(far.len() < 200);
    act(
        &mut rt,
        Action::Reload {
            now_ms: 2,
            nodes: flat(10),
            variables: Default::default(),
            seq: 0,
            applied: Vec::new(),
        },
    );
    // Ten rows are less than a window: the offset is clamped and all of them show.
    assert_eq!(shown_ids(&rt), app_ids(&rt));
    assert_eq!(shown_ids(&rt).len(), 10);
}

#[test]
fn the_accessibility_tree_says_how_long_the_list_is_and_where_a_row_sits() {
    let mut rt = window(flat(5_000));
    scroll_by(&mut rt, 20_000.0);
    let json = rt.accessibility_json();
    fn find<'a>(v: &'a serde_json::Value, key: &str) -> Option<&'a serde_json::Value> {
        if v["key"] == key {
            return Some(v);
        }
        v["children"].as_array()?.iter().find_map(|c| find(c, key))
    }
    let list = find(&json, "layer-list").expect("the list");
    assert_eq!(list["setSize"], 5_000, "{list}");
    let all = app_ids(&rt);
    let first = shown_ids(&rt)[0].clone();
    let row = find(list, &format!("layer-{first}")).expect("a drawn row");
    let at = all.iter().position(|id| *id == first).unwrap();
    assert_eq!(
        row["position"],
        at + 1,
        "its place in the list of 5,000: {row}"
    );
}

#[test]
fn the_keyboard_walks_the_list_past_the_rows_that_were_drawn_and_back() {
    let mut rt = window(flat(5_000));
    let all = app_ids(&rt);
    let drawn = shown_ids(&rt).len();
    // Tab goes row by row down the whole list, beyond the first window: the toolkit scrolls to a focus and draws the rows
    // that come next, so a person who holds Tab is never taken out of the list at the last row that was drawn.
    let steps = drawn * 3;
    for (i, id) in all.iter().enumerate().take(steps) {
        assert_eq!(
            common::tab(&mut rt, false),
            format!("pick-{id}"),
            "step {i}"
        );
    }
    assert!(
        element(&rt, &format!("layer-{}", all[0])).is_none(),
        "the first row is no longer drawn"
    );
    assert!(
        element(&rt, &format!("pick-{}", all[steps - 1])).is_some_and(|e| e.focused),
        "the focused row is drawn"
    );
    for id in all[..steps - 1].iter().rev() {
        assert_eq!(common::tab(&mut rt, true), format!("pick-{id}"));
    }
}

#[test]
fn the_keyboard_selects_a_row_that_was_not_drawn_when_the_walk_began() {
    let mut rt = window(flat(5_000));
    let all = app_ids(&rt);
    let target = all[150].clone();
    for _ in 0..151 {
        common::tab(&mut rt, false);
    }
    rt.key(rune::edit::KeyEvent {
        key: rune::edit::Key::Text(" ".into()),
        mods: Default::default(),
    });
    settle(&mut rt);
    assert_eq!(rt.state.app.state().selection, [target]);
}

/// The row of the pick button that has the focus, if a drawn element has it.
fn focused_row(rt: &common::Rt) -> Option<String> {
    rt.elements()
        .into_iter()
        .find(|e| e.focused)
        .and_then(|e| e.key)
}

/// MEASURED, pinned so that a fix in the toolkit flips it: the pinned Rune keeps a focused text field built when its row scrolls out, and
/// has nothing for a focused button, which a row's control is. The wheel leaves no element with the focus and the next Tab lands on a
/// row far from the one that had it. When this fails because the focus stayed, change it and delete the sentence in `docs/epics.md`.
#[test]
fn a_wheel_that_scrolls_the_focused_row_out_of_the_window_drops_the_focus() {
    let mut rt = window(flat(5_000));
    let all = app_ids(&rt);
    for id in &all[..3] {
        assert_eq!(common::tab(&mut rt, false), format!("pick-{id}"));
    }
    assert_eq!(focused_row(&rt).as_deref(), Some("pick-n4997"));
    scroll_by(&mut rt, 20_000.0);
    assert!(
        element(&rt, "pick-n4997").is_none(),
        "the focused row left the window"
    );
    assert_eq!(
        focused_row(&rt),
        None,
        "no element has the focus: the toolkit keeps no focused button built"
    );
    let landed = common::tab(&mut rt, false);
    let at = all
        .iter()
        .position(|id| format!("pick-{id}") == landed)
        .expect("a row of the list");
    assert!(
        at > 100,
        "Tab lands on {landed} (row {at}), not on the row after the one that had the focus"
    );
}

#[test]
fn the_list_is_as_long_as_its_rows_and_the_gaps_between_them() {
    // Rows are measured once drawn and estimated before: a wrong estimate shows in the length of the list, and in a jump with it.
    let rt = window(flat(5_000));
    let want = 5_000.0 * size::CONTROL_MD + 4_999.0;
    let got = rect(&rt, "layer-list")[3];
    assert!(
        (got - want).abs() <= want * 0.005,
        "the list is {got} high, its 5,000 rows and the 4,999 gaps between them make {want}"
    );
}

#[test]
fn the_window_is_the_viewport_and_a_margin_of_half_a_viewport() {
    // At the top of the list the margin is below the viewport only: half a viewport of rows (22 in view, 34 drawn, measured). The
    // toolkit's default margin of two viewports a side draws 67 here and about five viewports in the middle of the list, so this bound
    // is what keeps the tuning of `OVERSCAN` and `OVERSCAN_EDGE` in the panel.
    let rt = window(flat(5_000));
    let rows = shown_ids(&rt).len();
    let in_view = (SIZE.1 / (size::CONTROL_MD + 1.0)).ceil() as usize;
    assert!(rows >= in_view, "{rows} rows drawn, {in_view} in view");
    assert!(
        rows <= in_view * 2,
        "{rows} rows drawn for {in_view} in view: the margin is more than half a viewport"
    );
}

#[test]
fn the_newest_of_several_nodes_selected_at_once_is_the_row_shown() {
    let mut rt = window(flat(5_000));
    act(
        &mut rt,
        Action::Select {
            ids: vec!["n1000".into(), "n3000".into(), "n2000".into()],
        },
    );
    let pick = element(&rt, "pick-n2000").expect("the last of the selection is drawn");
    assert!(
        pick.rect[1] >= 0.0 && pick.rect[1] + pick.rect[3] <= SIZE.1 + 0.01,
        "inside the window: {:?}",
        pick.rect
    );
    assert!(
        element(&rt, "pick-n3000").is_none() && element(&rt, "pick-n1000").is_none(),
        "the others are not asked for"
    );
}
