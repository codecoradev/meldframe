//! Grid layout core, cells (E3.6 slice 2a, `docs/grid-layout.md` section 5.1, step 1): explicit cells, auto-placement
//! row by row with one cursor, spans, overlap and a cell that reaches past the last column. Every expected number is
//! worked out by hand in the comments.

// Under WASM the same tests run through wasm-bindgen-test (`just wasm-test`).
#[cfg(target_arch = "wasm32")]
use wasm_bindgen_test::wasm_bindgen_test as test;

mod common;

use common::{assert_box, node, rect_of};
use meldframe_protocol::{Node, Track, TrackKind};
use serde_json::{Value, json};

/// A frame of three fill columns, 300 wide, no gap and no padding, and `kids`: (id, fields) in sibling order. A child is
/// a rect that fills its column and is 10 high unless its fields say otherwise.
fn three_columns(kids: &[(&str, Value)]) -> Vec<Node> {
    let mut nodes = vec![node(
        "g",
        "frame",
        None,
        json!({
            "layout": "grid", "padding": 0, "gap": 0, "w": 300, "h": 300,
            "columns": [{ "kind": "fill" }, { "kind": "fill" }, { "kind": "fill" }]
        }),
    )];
    for (i, (id, fields)) in kids.iter().enumerate() {
        let mut f =
            json!({ "pos": format!("{}", (b'a' + i as u8) as char), "sw": "fill", "h": 10 });
        f.as_object_mut()
            .unwrap()
            .extend(fields.as_object().unwrap().clone());
        nodes.push(node(id, "rect", Some("g"), f));
    }
    nodes
}

/// The (column, row) of a child of `three_columns`, from 1, read off its box: columns are 100 wide, rows are 10 high
/// when the grid has no gap.
fn spot(nodes: &[Node], id: &str) -> (u32, u32) {
    let r = rect_of(nodes, id);
    ((r.x / 100.0) as u32 + 1, (r.y / 10.0) as u32 + 1)
}

#[test]
fn the_card_grid_of_the_note_has_its_header_across_the_columns_and_the_next_child_below() {
    // docs/grid-layout.md 4.1: width 600, padding 16, gap 12, columns fill, fill, fixed 160, one fixed row of 64. The
    // content box is 568; the fill columns share 568 - 160 - 24 = 384, so 192 each, at x = 16, 220 and 424. The header
    // is in row 1 across all three: 16 to 584, 64 high. `a` has no cell and takes row 2 (hug, 120), column 1.
    let nodes = [
        node(
            "g",
            "frame",
            None,
            json!({
                "layout": "grid", "w": 600, "h": 400, "padding": 16, "gap": 12,
                "columns": [{ "kind": "fill" }, { "kind": "fill" }, { "kind": "fixed", "size": 160 }],
                "rows": [{ "kind": "fixed", "size": 64 }]
            }),
        ),
        node(
            "head",
            "rect",
            Some("g"),
            json!({ "pos": "a", "sw": "fill", "sh": "fill", "cell": { "col": 1, "row": 1, "colSpan": 3 } }),
        ),
        node(
            "a",
            "frame",
            Some("g"),
            json!({ "pos": "b", "sw": "fill", "h": 120 }),
        ),
    ];
    assert_box("head", rect_of(&nodes, "head"), 16.0, 16.0, 568.0, 64.0);
    assert_box("a", rect_of(&nodes, "a"), 16.0, 92.0, 192.0, 120.0);
}

#[test]
fn children_with_no_cell_fill_the_cells_row_by_row() {
    let nodes = three_columns(&[
        ("a", json!({})),
        ("b", json!({})),
        ("c", json!({})),
        ("d", json!({})),
        ("e", json!({})),
    ]);
    let got: Vec<_> = ["a", "b", "c", "d", "e"].map(|id| spot(&nodes, id)).into();
    assert_eq!(got, [(1, 1), (2, 1), (3, 1), (1, 2), (2, 2)]);
}

#[test]
fn explicit_cells_go_first_and_the_auto_children_walk_round_them() {
    // `b` is the explicit one, at column 2, row 1, though it comes second in sibling order. The cursor skips its cell.
    let nodes = three_columns(&[
        ("a", json!({})),
        ("b", json!({ "cell": { "col": 2, "row": 1 } })),
        ("c", json!({})),
        ("d", json!({})),
        ("e", json!({})),
    ]);
    let got: Vec<_> = ["a", "b", "c", "d", "e"].map(|id| spot(&nodes, id)).into();
    // a takes (1,1), c skips (2,1) and takes (3,1), d and e open row 2.
    assert_eq!(got, [(1, 1), (2, 1), (3, 1), (1, 2), (2, 2)]);
}

#[test]
fn an_explicit_cell_that_comes_later_still_keeps_the_cell_from_the_auto_children() {
    // The explicit `c` is at (1, 1) although `a` comes before it: explicit cells are placed first, so `a` moves on.
    let nodes = three_columns(&[
        ("a", json!({})),
        ("b", json!({})),
        ("c", json!({ "cell": { "col": 1, "row": 1 } })),
    ]);
    assert_eq!(spot(&nodes, "c"), (1, 1));
    assert_eq!(spot(&nodes, "a"), (2, 1));
    assert_eq!(spot(&nodes, "b"), (3, 1));
}

#[test]
fn a_span_that_does_not_fit_the_rest_of_the_row_starts_the_next_row() {
    // Two columns of a three column row are left after `a`; `b` spans two and fits, `c` spans two and does not fit in
    // the one that is left, so it opens row 2, and `d` (span 2) does not fit beside it either.
    let nodes = three_columns(&[
        ("a", json!({})),
        ("b", json!({ "cell": { "colSpan": 2 } })),
        ("c", json!({ "cell": { "colSpan": 2 } })),
        ("d", json!({ "cell": { "colSpan": 2 } })),
    ]);
    assert_eq!(spot(&nodes, "a"), (1, 1));
    assert_eq!(spot(&nodes, "b"), (2, 1));
    assert_eq!(spot(&nodes, "c"), (1, 2));
    assert_eq!(spot(&nodes, "d"), (1, 3));
    // `b` is two columns wide: 200.
    assert_box("b", rect_of(&nodes, "b"), 100.0, 0.0, 200.0, 10.0);
}

#[test]
fn the_cursor_never_goes_back_to_fill_a_hole() {
    // `a` takes columns 1 and 2 of row 1, `b` (span 2) cannot fit in column 3 and opens row 2. `c` (span 1) goes after
    // `b` in row 2, column 3, and not back into the hole at row 1, column 3: the placement is sparse, as CSS's default.
    let nodes = three_columns(&[
        ("a", json!({ "cell": { "colSpan": 2 } })),
        ("b", json!({ "cell": { "colSpan": 2 } })),
        ("c", json!({})),
    ]);
    assert_eq!(spot(&nodes, "c"), (3, 2));
}

#[test]
fn a_row_span_holds_the_cells_below_it_against_the_auto_children() {
    // `a` spans two rows in column 1. `b`, `c` take row 1, columns 2 and 3; `d` opens row 2 and skips column 1. Both
    // rows are fixed at 10, so `a`, which fills its height, is 20 high.
    let mut nodes = three_columns(&[
        ("a", json!({ "cell": { "rowSpan": 2 }, "sh": "fill" })),
        ("b", json!({})),
        ("c", json!({})),
        ("d", json!({})),
    ]);
    let fixed = Track {
        kind: TrackKind::Fixed,
        size: Some(10.0),
    };
    nodes[0].rows = vec![fixed, fixed];
    assert_eq!(spot(&nodes, "b"), (2, 1));
    assert_eq!(spot(&nodes, "c"), (3, 1));
    assert_eq!(spot(&nodes, "d"), (2, 2));
    assert_box("a", rect_of(&nodes, "a"), 0.0, 0.0, 100.0, 20.0);
}

#[test]
fn two_children_in_one_cell_are_both_drawn_there() {
    let nodes = three_columns(&[
        ("a", json!({ "cell": { "col": 2, "row": 1 } })),
        ("b", json!({ "cell": { "col": 2, "row": 1 } })),
        ("c", json!({})),
    ]);
    assert_box("a", rect_of(&nodes, "a"), 100.0, 0.0, 100.0, 10.0);
    assert_box("b", rect_of(&nodes, "b"), 100.0, 0.0, 100.0, 10.0);
    // The auto child takes the first cell that no explicit one holds.
    assert_eq!(spot(&nodes, "c"), (1, 1));
}

#[test]
fn a_cell_past_the_last_column_is_auto_placed_with_its_span_cut_to_fit() {
    // `a` asks for column 3 with a span of 2: it reaches column 4 of 3. It is placed as an auto child, span 2, at the
    // cursor's start (1, 1). `b` asks for column 4: also outside, auto, span 1, after `a`.
    let nodes = three_columns(&[
        ("a", json!({ "cell": { "col": 3, "row": 1, "colSpan": 2 } })),
        ("b", json!({ "cell": { "col": 4, "row": 1 } })),
    ]);
    assert_box("a", rect_of(&nodes, "a"), 0.0, 0.0, 200.0, 10.0);
    assert_eq!(spot(&nodes, "b"), (3, 1));
    // A span wider than the grid is cut to the grid.
    let wide = three_columns(&[("a", json!({ "cell": { "col": 2, "row": 1, "colSpan": 9 } }))]);
    assert_box("wide", rect_of(&wide, "a"), 0.0, 0.0, 300.0, 10.0);
}

#[test]
fn a_cell_with_only_a_column_or_only_a_row_is_auto_placed() {
    // The model refuses a half cell at write; the core still copes with one that arrived another way.
    let nodes = three_columns(&[
        ("a", json!({ "cell": { "col": 3 } })),
        ("b", json!({ "cell": { "row": 4 } })),
    ]);
    assert_eq!(spot(&nodes, "a"), (1, 1));
    assert_eq!(spot(&nodes, "b"), (2, 1));
}

#[test]
fn rows_between_the_explicit_ones_and_a_cell_far_down_are_empty_hug_rows() {
    // One fixed row of 20, gap 5, and a child at row 4: rows 2 and 3 exist and hold nothing (hug, 0). The child is at
    // 20 + 5 + 0 + 5 + 0 + 5 = 35.
    let nodes = [
        node(
            "g",
            "frame",
            None,
            json!({
                "layout": "grid", "padding": 0, "gap": 5, "w": 100, "h": 300,
                "rows": [{ "kind": "fixed", "size": 20 }]
            }),
        ),
        node(
            "a",
            "rect",
            Some("g"),
            json!({ "sw": "fill", "h": 10, "cell": { "col": 1, "row": 4 } }),
        ),
    ];
    assert_box("a", rect_of(&nodes, "a"), 0.0, 35.0, 100.0, 10.0);
}

#[test]
fn a_cell_on_a_child_of_a_frame_that_is_not_a_grid_is_ignored() {
    // The fields are kept when a frame stops being a grid, and a column lays out as before.
    let nodes = [
        node(
            "g",
            "frame",
            None,
            json!({
                "layout": "column", "padding": 0, "gap": 0, "w": 100, "h": 100,
                "columns": [{ "kind": "fixed", "size": 50 }]
            }),
        ),
        node(
            "a",
            "rect",
            Some("g"),
            json!({ "w": 20, "h": 10, "cell": { "col": 2, "row": 3 } }),
        ),
    ];
    assert_box("a", rect_of(&nodes, "a"), 0.0, 0.0, 20.0, 10.0);
}
