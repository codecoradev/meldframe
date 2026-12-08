//! A drop in a grid frame: the slot is where the pointer sits in the reading order of the cells (row by row), also when
//! the pointer is in a gap between them and the cells of one row are not equally tall. `App::drop_preview` (the slot
//! and its insertion line) and the drop itself read one decision, and these tests hold the two to each other.

// Under WASM the same tests run through wasm-bindgen-test (`just wasm-test`).
#[cfg(target_arch = "wasm32")]
use wasm_bindgen_test::wasm_bindgen_test as test;

mod layout_fixture;
use layout_fixture::*;
use meldframe_app::{App, DropSlot};
use meldframe_protocol::{Command, Node};
use serde_json::json;

/// A grid `gg` of two columns of 100 (padding 10, gap 10, rows of the cells' own height) with `a` and `b` in the first
/// row (`a` 80 tall, `b` 20), `c` and `d` in the second and `e`, the node the tests drag, alone in the third. Each box is
/// 30 wide, at the start of its cell: `a` is x 10 to 40, y 10 to 90; `b` x 120 to 150, y 10 to 30; `c` x 10 to 40, y 100
/// to 120; `d` x 120 to 150, y 100 to 120; `e` x 10 to 40, y 130 to 150.
fn unequal_rows() -> App {
    let kid = |id: &str, pos: &str, h: u32| json!({"id": id, "type": "rect", "parentId": "gg", "pos": pos, "w": 30, "h": h});
    let nodes: Vec<Node> = serde_json::from_value(json!([
        {"id": "gg", "type": "frame", "pos": "a0", "w": 220, "h": 400, "layout": "grid", "padding": 10, "gap": 10,
         "columns": [{"kind": "fixed", "size": 100}, {"kind": "fixed", "size": 100}]},
        kid("a", "a0", 80), kid("b", "a1", 20), kid("c", "a2", 20), kid("d", "a3", 20), kid("e", "a4", 20)
    ]))
    .unwrap();
    let a = app_of(nodes, true);
    assert_eq!(box_of(&a, "a"), (10.0, 10.0, 30.0, 80.0));
    assert_eq!(box_of(&a, "b"), (120.0, 10.0, 30.0, 20.0));
    assert_eq!(box_of(&a, "c"), (10.0, 100.0, 30.0, 20.0));
    assert_eq!(box_of(&a, "d"), (120.0, 100.0, 30.0, 20.0));
    assert_eq!(box_of(&a, "e"), (10.0, 130.0, 30.0, 20.0));
    a
}

fn slot(a: &App, at: (f64, f64)) -> DropSlot {
    a.drop_preview("e", at, (0.0, 0.0))
        .expect("a slot in the grid")
}

/// Drops `e` at `at` on a fresh grid and says which sibling the one reorder put it before (None: last, which is where `e`
/// already is, so nothing is sent).
fn dropped_before(at: (f64, f64)) -> Option<String> {
    let mut a = unequal_rows();
    let sent = drop_node(&mut a, "e", at, (0.0, 0.0));
    match sent.as_slice() {
        [Command::Reorder { before, .. }] => before.clone(),
        [] => None,
        other => panic!("one reorder expected at {at:?}, got {other:?}"),
    }
}

#[test]
fn a_pointer_in_the_gap_beside_a_tall_cell_is_after_it_and_before_the_short_cell_of_its_row() {
    // x 80 is in the gap between the columns, y 60 is inside the row of `a` and `b` (y 10 to 90) but below `b`, which is
    // only 20 tall. The pointer reads after `a` and before `b`; the middles of the boxes (`b` at y 20) said after both.
    let at = (80.0, 60.0);
    assert_eq!(dropped_before(at).as_deref(), Some("b"));
    let a = unequal_rows();
    let s = slot(&a, at);
    assert_eq!((s.frame.as_str(), s.index), ("gg", 1));
    // The line is drawn before the cell the index names: across the left edge of `b` (x 120), the height of the cells.
    assert_eq!((s.line.x, s.line.w), (118.0, 4.0));
    assert_eq!((s.line.y, s.line.h), (10.0, 110.0));
}

#[test]
fn the_slot_and_its_line_agree_for_a_pointer_in_every_part_of_the_grid() {
    let a = unequal_rows();
    // (pointer, the sibling the slot is before, None for after the last).
    let cases: [((f64, f64), Option<&str>); 9] = [
        ((20.0, 50.0), Some("a")),  // over `a`
        ((130.0, 20.0), Some("b")), // over `b`
        ((5.0, 50.0), Some("a")),   // in the padding left of the first cell
        ((80.0, 20.0), Some("b")),  // in the column gap, level with `b`
        ((20.0, 95.0), Some("c")),  // in the row gap under `a`: before the second row
        ((80.0, 95.0), Some("c")),  // in the row gap, between the columns
        ((200.0, 60.0), Some("c")), // right of the first row, under `b`: after the end of its row
        ((80.0, 110.0), Some("d")), // in the gap of the second row
        ((200.0, 300.0), None),     // below every cell
    ];
    let names = ["a", "b", "c", "d"];
    for (at, before) in cases {
        let s = slot(&a, at);
        let want = before.map_or(names.len(), |b| names.iter().position(|n| *n == b).unwrap());
        assert_eq!(s.index, want, "the index at {at:?}");
        match names.get(s.index) {
            // Before a cell: the line is across its left edge.
            Some(n) => assert_eq!(
                (s.line.x, s.line.w),
                (box_of(&a, n).0 - 2.0, 4.0),
                "the line at {at:?}"
            ),
            // After the last cell: across its right edge.
            None => assert_eq!(
                (s.line.x, s.line.w),
                (148.0, 4.0),
                "the line after the last cell, at {at:?}"
            ),
        }
        // The drop does what the preview showed.
        assert_eq!(dropped_before(at).as_deref(), before, "the drop at {at:?}");
    }
}

#[test]
fn a_grid_wider_than_a_million_units_reads_row_by_row_all_the_same() {
    // A grid that hugs its twelve columns of 100,000 (a frame is stored at most 100,000 wide, so only a hug one is wider
    // than a million): the cells of the first row reach x 1,100,010, far past the 1e6 that a key made as
    // `y * 1e6 + x` would mix the rows with. (The rule held here before the key was changed, which `drop_order`'s own
    // tests show; this keeps it held through the app.)
    let kid = |id: String, pos: String| json!({"id": id, "type": "rect", "parentId": "gg", "pos": pos, "w": 30, "h": 20});
    let columns: Vec<_> = (0..12)
        .map(|_| json!({"kind": "fixed", "size": 100000}))
        .collect();
    let mut list = vec![
        json!({"id": "gg", "type": "frame", "pos": "a0", "w": 100, "sw": "hug", "h": 200,
        "layout": "grid", "padding": 10, "gap": 0, "columns": columns,
        "rows": [{"kind": "fixed", "size": 50}, {"kind": "fixed", "size": 50}]}),
    ];
    // 24 cells in two rows.
    for i in 0..24 {
        list.push(kid(
            format!("c{i:02}"),
            format!("a{}", char::from(b'a' + i as u8)),
        ));
    }
    // `e` is a rectangle on the page, dropped into the grid.
    list.push(json!({"id": "e", "type": "rect", "pos": "a1", "x": 0, "y": 900, "w": 30, "h": 20}));
    let nodes: Vec<Node> = serde_json::from_value(json!(list)).unwrap();
    let a = app_of(nodes, true);
    assert_eq!(box_of(&a, "c11").0, 1_100_010.0);
    assert_eq!(box_of(&a, "c12"), (10.0, 60.0, 30.0, 20.0));
    let at = |x, y| a.drop_preview("e", (x, y), (0.0, 0.0)).unwrap().index;
    assert_eq!(
        at(60.0, 20.0),
        1,
        "between the first two cells of the first row"
    );
    assert_eq!(
        at(1_150_000.0, 20.0),
        12,
        "past the last cell of the first row"
    );
    assert_eq!(
        at(60.0, 70.0),
        13,
        "between the first two cells of the second row"
    );
    assert_eq!(at(1_150_000.0, 40.0), 12, "in the gap under the first row");
    assert_eq!(
        at(1_150_000.0, 70.0),
        24,
        "past the last cell of the second row"
    );
}
