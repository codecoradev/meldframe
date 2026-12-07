//! Grid layout core (E3.6 slice 2a, `docs/grid-layout.md` section 5.1): fixed and fill tracks, gap, padding and the
//! implicit hug rows. Every expected number is worked out by hand in the comments. The grid frames are built here at the
//! layout seam, through the model fields, because the guard of slice 1 refuses `layout: grid` on the command path until
//! slice 3.

// Under WASM the same tests run through wasm-bindgen-test (`just wasm-test`).
#[cfg(target_arch = "wasm32")]
use wasm_bindgen_test::wasm_bindgen_test as test;

mod common;

use common::{assert_box, node, rect_of};
use meldframe_protocol::Node;
use serde_json::{Value, json};

/// A grid frame `g` with `frame` as its fields, then `kids` as rects that are `sw: fill`, 30 high, in sibling order.
fn grid(frame: Value, kids: &[&str]) -> Vec<Node> {
    let mut nodes = vec![node("g", "frame", None, frame)];
    for (i, id) in kids.iter().enumerate() {
        let pos = ((b'a' + i as u8) as char).to_string();
        nodes.push(node(
            id,
            "rect",
            Some("g"),
            json!({ "pos": pos, "sw": "fill", "h": 30 }),
        ));
    }
    nodes
}

#[test]
fn four_fill_children_fill_the_tracks_row_by_row() {
    // 400 x 200, no padding, gap 10, columns fixed 100, fill 1, fill 2. Free space: 400 - 100 - 2 * 10 = 280, shared 1
    // to 2: 280 / 3 = 93.333 and 186.667. The fourth child opens a second row, which is hug (30 high).
    let nodes = grid(
        json!({
            "layout": "grid", "padding": 0, "w": 400, "h": 200, "gap": 10,
            "columns": [
                { "kind": "fixed", "size": 100 },
                { "kind": "fill" },
                { "kind": "fill", "size": 2 },
            ]
        }),
        &["a", "b", "c", "d"],
    );
    let third = 280.0 / 3.0;
    assert_box("a", rect_of(&nodes, "a"), 0.0, 0.0, 100.0, 30.0);
    assert_box("b", rect_of(&nodes, "b"), 110.0, 0.0, third, 30.0);
    let c_x = 110.0 + third + 10.0;
    assert_box("c", rect_of(&nodes, "c"), c_x, 0.0, 2.0 * third, 30.0);
    assert_box("d", rect_of(&nodes, "d"), 0.0, 40.0, 100.0, 30.0);
    // The frame keeps its size.
    assert_box("g", rect_of(&nodes, "g"), 0.0, 0.0, 400.0, 200.0);
}

#[test]
fn padding_moves_the_tracks_and_takes_room_from_the_fill_tracks() {
    // Padding 20, except the left side 10: the content box is 400 - 10 - 20 = 370 wide. Columns fixed 60 and fill: the
    // fill track is 370 - 60 - 8 (gap) = 302 wide and starts at 10 + 60 + 8 = 78.
    let nodes = grid(
        json!({
            "layout": "grid", "w": 400, "h": 200, "gap": 8, "padding": 20, "padL": 10,
            "columns": [{ "kind": "fixed", "size": 60 }, { "kind": "fill" }]
        }),
        &["a", "b"],
    );
    assert_box("a", rect_of(&nodes, "a"), 10.0, 20.0, 60.0, 30.0);
    assert_box("b", rect_of(&nodes, "b"), 78.0, 20.0, 302.0, 30.0);
}

#[test]
fn a_grid_with_no_columns_has_one_fill_column() {
    // The default list is one fill column: every child fills the content box and the rows stack with the gap.
    let nodes = grid(
        json!({ "layout": "grid", "w": 300, "h": 200, "gap": 6, "padding": 10 }),
        &["a", "b"],
    );
    assert_box("a", rect_of(&nodes, "a"), 10.0, 10.0, 280.0, 30.0);
    assert_box("b", rect_of(&nodes, "b"), 10.0, 46.0, 280.0, 30.0);
}

#[test]
fn explicit_rows_are_sized_by_their_tracks_and_the_rows_past_them_are_hug() {
    // Rows: fixed 50, fill 1, then an implicit hug row (the third child, 30 high). Gaps: 2 * 10. The fill row gets
    // 200 - 50 - 30 - 20 = 100. The two fill-height children take their rows; the third keeps its own 30.
    let mut nodes = vec![node(
        "g",
        "frame",
        None,
        json!({
            "layout": "grid", "padding": 0, "w": 100, "h": 200, "gap": 10,
            "rows": [{ "kind": "fixed", "size": 50 }, { "kind": "fill" }]
        }),
    )];
    for (id, pos, sh) in [("a", "a", "fill"), ("b", "b", "fill"), ("c", "c", "fixed")] {
        nodes.push(node(
            id,
            "rect",
            Some("g"),
            json!({ "pos": pos, "sw": "fill", "sh": sh, "h": 30 }),
        ));
    }
    assert_box("a", rect_of(&nodes, "a"), 0.0, 0.0, 100.0, 50.0);
    assert_box("b", rect_of(&nodes, "b"), 0.0, 60.0, 100.0, 100.0);
    assert_box("c", rect_of(&nodes, "c"), 0.0, 170.0, 100.0, 30.0);
}

#[test]
fn a_hug_row_is_as_tall_as_the_tallest_child_with_its_margins() {
    // Two children in one row of a two-column grid: heights 20 and 40 + margins 5 and 5 = 50. The next row starts at
    // 50 + gap 10 = 60.
    let nodes = [
        node(
            "g",
            "frame",
            None,
            json!({
                "layout": "grid", "padding": 0, "w": 200, "h": 200, "gap": 10,
                "columns": [{ "kind": "fill" }, { "kind": "fill" }]
            }),
        ),
        node(
            "a",
            "rect",
            Some("g"),
            json!({ "pos": "a", "sw": "fill", "h": 20 }),
        ),
        node(
            "b",
            "rect",
            Some("g"),
            json!({ "pos": "b", "sw": "fill", "h": 40, "marT": 5, "marB": 5 }),
        ),
        node(
            "c",
            "rect",
            Some("g"),
            json!({ "pos": "c", "sw": "fill", "h": 10 }),
        ),
    ];
    assert_box("a", rect_of(&nodes, "a"), 0.0, 0.0, 95.0, 20.0);
    assert_box("b", rect_of(&nodes, "b"), 105.0, 5.0, 95.0, 40.0);
    assert_box("c", rect_of(&nodes, "c"), 0.0, 60.0, 95.0, 10.0);
}

#[test]
fn a_hug_column_is_as_wide_as_the_widest_single_cell_child() {
    // Columns: hug and fill. The hug column is the widest child that starts in it: 70 (a, 50 + margins 10 + 10) against
    // 40 (c) is 70. The fill column takes 300 - 70 - 10 = 220.
    let nodes = [
        node(
            "g",
            "frame",
            None,
            json!({
                "layout": "grid", "padding": 0, "w": 300, "h": 100, "gap": 10,
                "columns": [{ "kind": "hug" }, { "kind": "fill" }]
            }),
        ),
        node(
            "a",
            "rect",
            Some("g"),
            json!({ "pos": "a", "w": 50, "h": 20, "marL": 10, "marR": 10 }),
        ),
        node(
            "b",
            "rect",
            Some("g"),
            json!({ "pos": "b", "sw": "fill", "h": 20 }),
        ),
        node(
            "c",
            "rect",
            Some("g"),
            json!({ "pos": "c", "w": 40, "h": 20 }),
        ),
    ];
    assert_box("a", rect_of(&nodes, "a"), 10.0, 0.0, 50.0, 20.0);
    assert_box("b", rect_of(&nodes, "b"), 80.0, 0.0, 220.0, 20.0);
    assert_box("c", rect_of(&nodes, "c"), 0.0, 30.0, 40.0, 20.0);
}

#[test]
fn the_children_of_a_grid_are_placed_inside_a_grid_that_is_itself_offset() {
    // The frame is at (50, 60) in the file; the boxes of its children are in file coordinates.
    let nodes = grid(
        json!({
            "layout": "grid", "x": 50, "y": 60, "w": 220, "h": 100, "padding": 5, "gap": 0,
            "columns": [{ "kind": "fixed", "size": 100 }, { "kind": "fill" }]
        }),
        &["a", "b"],
    );
    assert_box("a", rect_of(&nodes, "a"), 55.0, 65.0, 100.0, 30.0);
    // Fill: 220 - 10 - 100 = 110.
    assert_box("b", rect_of(&nodes, "b"), 155.0, 65.0, 110.0, 30.0);
}

#[test]
fn a_nested_grid_fills_its_cell_and_lays_its_own_children_out_in_it() {
    // The outer columns are 90 and 300 - 90 - 10 = 200. The inner grid is a fill child in the second column, so it is
    // 200 x 100 at (100, 0); its one fill column is 200 - 2 * 5 = 190 wide.
    let nodes = [
        node(
            "g",
            "frame",
            None,
            json!({
                "layout": "grid", "padding": 0, "w": 300, "h": 100, "gap": 10,
                "columns": [{ "kind": "fixed", "size": 90 }, { "kind": "fill" }]
            }),
        ),
        node(
            "inner",
            "frame",
            Some("g"),
            json!({
                "layout": "grid", "sw": "fill", "sh": "fill", "padding": 5,
                "cell": { "col": 2, "row": 1 }
            }),
        ),
        node(
            "leaf",
            "rect",
            Some("inner"),
            json!({ "sw": "fill", "h": 10 }),
        ),
    ];
    assert_box("inner", rect_of(&nodes, "inner"), 100.0, 0.0, 200.0, 100.0);
    assert_box("leaf", rect_of(&nodes, "leaf"), 105.0, 5.0, 190.0, 10.0);
}

#[test]
fn a_fill_child_whose_span_holds_a_hug_track_keeps_its_own_size() {
    // Columns hug and fill. `b` (80 wide, in the hug column of row 2) makes that column 80; `a` is fill on the width in
    // the same column of row 1 and keeps its stored 50, because a stretched item in a hug track would count its own
    // content (rule G6, b): it is not stretched to 80.
    let nodes = [
        node(
            "g",
            "frame",
            None,
            json!({
                "layout": "grid", "padding": 0, "gap": 0, "w": 300, "h": 100,
                "columns": [{ "kind": "hug" }, { "kind": "fill" }]
            }),
        ),
        node(
            "a",
            "rect",
            Some("g"),
            json!({ "pos": "a", "sw": "fill", "w": 50, "h": 10 }),
        ),
        node(
            "x",
            "rect",
            Some("g"),
            json!({ "pos": "b", "w": 5, "h": 10 }),
        ),
        node(
            "b",
            "rect",
            Some("g"),
            json!({ "pos": "c", "w": 80, "h": 10 }),
        ),
    ];
    assert_box("a", rect_of(&nodes, "a"), 0.0, 0.0, 50.0, 10.0);
    assert_box("b", rect_of(&nodes, "b"), 0.0, 10.0, 80.0, 10.0);
    // The fill column starts after the hug one.
    assert_box("x", rect_of(&nodes, "x"), 80.0, 0.0, 5.0, 10.0);
}
