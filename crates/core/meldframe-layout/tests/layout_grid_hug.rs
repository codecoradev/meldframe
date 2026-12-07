//! Grid layout core, hug (E3.6 slice 2b, `docs/grid-layout.md` sections 5.1 step 5 and 5.2, rule G6): a grid frame that
//! hugs an axis is as large as its tracks, the fill tracks of such a frame are sized as hug (G6 a), and a fill child whose
//! span holds a hug track keeps its stored size (G6 b). The stored `w` and `h` of a hug frame are set to 999 in these
//! tests, so a result that reads them shows. Every expected number is worked out by hand in the comments.

// Under WASM the same tests run through wasm-bindgen-test (`just wasm-test`).
#[cfg(target_arch = "wasm32")]
use wasm_bindgen_test::wasm_bindgen_test as test;

mod common;

use common::{assert_box, node, rect_of};
use meldframe_protocol::Node;
use serde_json::{Value, json};

/// A grid frame `g` with `frame` merged over `padding: 0, gap: 0` and a stored size of 999 by 999, then `kids` as
/// `(id, kind, fields)` in sibling order.
fn grid(frame: Value, kids: &[(&str, &str, Value)]) -> Vec<Node> {
    let mut f = json!({ "layout": "grid", "padding": 0, "gap": 0, "w": 999, "h": 999 });
    f.as_object_mut()
        .unwrap()
        .extend(frame.as_object().unwrap().clone());
    let mut nodes = vec![node("g", "frame", None, f)];
    for (id, kind, fields) in kids {
        let mut k = json!({ "pos": id });
        k.as_object_mut()
            .unwrap()
            .extend(fields.as_object().unwrap().clone());
        nodes.push(node(id, kind, Some("g"), k));
    }
    nodes
}

fn rect(w: u32, h: u32) -> Value {
    json!({ "w": w, "h": h })
}

#[test]
fn a_hug_frame_is_the_sum_of_its_tracks_gaps_and_padding() {
    // Padding 10, gap 8. Columns fixed 50 and hug; `a` (30 by 20) is in the fixed one, `b` (70 by 25) in the hug one. Width:
    // 50 + 8 + 70 + 20 = 148. Rows are hug: row 1 is the taller of 20 and 25. Height: 25 + 20 = 45.
    let nodes = grid(
        json!({
            "sw": "hug", "sh": "hug", "padding": 10, "gap": 8,
            "columns": [{ "kind": "fixed", "size": 50 }, { "kind": "hug" }]
        }),
        &[("a", "rect", rect(30, 20)), ("b", "rect", rect(70, 25))],
    );
    assert_box("g", rect_of(&nodes, "g"), 0.0, 0.0, 148.0, 45.0);
    assert_box("a", rect_of(&nodes, "a"), 10.0, 10.0, 30.0, 20.0);
    assert_box("b", rect_of(&nodes, "b"), 68.0, 10.0, 70.0, 25.0);
}

#[test]
fn the_margins_of_a_child_are_inside_the_hug_track() {
    // `a` is 30 by 20 with margins 5 on every side: its track is 40 wide and 30 high, so the frame is 40 by 30.
    let nodes = grid(
        json!({ "sw": "hug", "sh": "hug" }),
        &[(
            "a",
            "rect",
            json!({ "w": 30, "h": 20, "marL": 5, "marR": 5, "marT": 5, "marB": 5 }),
        )],
    );
    assert_box("g", rect_of(&nodes, "g"), 0.0, 0.0, 40.0, 30.0);
    assert_box("a", rect_of(&nodes, "a"), 5.0, 5.0, 30.0, 20.0);
}

#[test]
fn a_hug_frame_with_no_children_is_its_fixed_tracks_and_padding() {
    // Columns fixed 50 and 20, one fixed row of 30, gap 4, padding 6: 50 + 4 + 20 + 12 = 86 wide, 30 + 12 = 42 high.
    let nodes = grid(
        json!({
            "sw": "hug", "sh": "hug", "padding": 6, "gap": 4,
            "columns": [{ "kind": "fixed", "size": 50 }, { "kind": "fixed", "size": 20 }],
            "rows": [{ "kind": "fixed", "size": 30 }]
        }),
        &[],
    );
    assert_box("g", rect_of(&nodes, "g"), 0.0, 0.0, 86.0, 42.0);
}

#[test]
fn an_empty_hug_frame_with_no_tracks_is_its_padding() {
    // The default column is a fill column, which a hug frame sizes as hug: nothing in it, so 0. Padding 7 on every side.
    let nodes = grid(json!({ "sw": "hug", "sh": "hug", "padding": 7 }), &[]);
    assert_box("g", rect_of(&nodes, "g"), 0.0, 0.0, 14.0, 14.0);
}

#[test]
fn the_fill_columns_of_a_hug_frame_are_sized_as_hug_and_their_weights_mean_nothing() {
    // Rule G6 (a). Columns fill 1 and fill 2 under a hug width. `a` is fill on the width with a stored 40 (G6 b: kept), `b`
    // is fixed 60. Each column is as wide as what is in it: 40 and 60, so the frame is 100 wide, whatever the weights.
    let nodes = grid(
        json!({ "sw": "hug", "sh": "hug", "columns": [{ "kind": "fill" }, { "kind": "fill", "size": 2 }] }),
        &[
            ("a", "rect", json!({ "sw": "fill", "w": 40, "h": 10 })),
            ("b", "rect", rect(60, 10)),
        ],
    );
    assert_box("g", rect_of(&nodes, "g"), 0.0, 0.0, 100.0, 10.0);
    assert_box("a", rect_of(&nodes, "a"), 0.0, 0.0, 40.0, 10.0);
    assert_box("b", rect_of(&nodes, "b"), 40.0, 0.0, 60.0, 10.0);
}

#[test]
fn the_fill_rows_of_a_hug_frame_are_sized_as_hug_too() {
    // Fixed width, hug height, rows fixed 30 and fill, gap 4. The fill row is hug: its child `b` is fill on the height with
    // a stored 20 (kept), so the frame is 30 + 4 + 20 = 54 high.
    let nodes = grid(
        json!({
            "w": 100, "sh": "hug", "gap": 4,
            "rows": [{ "kind": "fixed", "size": 30 }, { "kind": "fill" }]
        }),
        &[
            ("a", "rect", rect(10, 10)),
            ("b", "rect", json!({ "sh": "fill", "w": 10, "h": 20 })),
        ],
    );
    assert_box("g", rect_of(&nodes, "g"), 0.0, 0.0, 100.0, 54.0);
    assert_box("b", rect_of(&nodes, "b"), 0.0, 34.0, 10.0, 20.0);
}

#[test]
fn an_axis_that_does_not_hug_keeps_its_fill_tracks() {
    // Hug width, fixed height 100: the fill rows still share the height, 50 each (gap 0); the hug width is the one
    // child's 30. The child of row 2 is fill on the height and takes the whole row.
    let nodes = grid(
        json!({
            "sw": "hug", "h": 100,
            "rows": [{ "kind": "fill" }, { "kind": "fill" }]
        }),
        &[
            ("a", "rect", rect(30, 10)),
            ("b", "rect", json!({ "sh": "fill", "w": 30, "h": 5 })),
        ],
    );
    assert_box("g", rect_of(&nodes, "g"), 0.0, 0.0, 30.0, 100.0);
    assert_box("b", rect_of(&nodes, "b"), 0.0, 50.0, 30.0, 50.0);
}

#[test]
fn a_hug_text_sizes_its_hug_column_and_row_from_the_measurer() {
    // The stub measures 5 px a character and 12 a line at font size 10: "hello" is 25 by 12. Padding 4: 33 by 20.
    let nodes = grid(
        json!({ "sw": "hug", "sh": "hug", "padding": 4 }),
        &[(
            "t",
            "text",
            json!({ "text": "hello", "fontSize": 10, "sw": "hug", "sh": "hug" }),
        )],
    );
    assert_box("g", rect_of(&nodes, "g"), 0.0, 0.0, 33.0, 20.0);
    assert_box("t", rect_of(&nodes, "t"), 4.0, 4.0, 25.0, 12.0);
}

#[test]
fn a_hug_text_in_a_fill_column_wraps_at_the_column_width_and_decides_the_hug_height() {
    // Width 35 with padding 5 leaves a column of 25 (fill). "aa bb cc" breaks into "aa bb" and "cc": 24 high, so the frame
    // that hugs the height is 24 + 10 = 34 high.
    let nodes = grid(
        json!({ "w": 35, "sh": "hug", "padding": 5 }),
        &[(
            "t",
            "text",
            json!({ "text": "aa bb cc", "fontSize": 10, "sw": "fill", "sh": "hug" }),
        )],
    );
    assert_box("g", rect_of(&nodes, "g"), 0.0, 0.0, 35.0, 34.0);
    assert_box("t", rect_of(&nodes, "t"), 5.0, 5.0, 25.0, 24.0);
}

#[test]
fn a_hug_frame_that_a_parent_stretches_wraps_its_text_at_that_width() {
    // A column parent 25 wide, hug high. Its child is a grid, fill on the width and hug on the height, with one fill
    // column and a text "aa bb cc" that wraps at 25: the grid is 24 high and so is the parent.
    let nodes = [
        node(
            "p",
            "frame",
            None,
            json!({ "layout": "column", "padding": 0, "gap": 0, "w": 25, "sh": "hug" }),
        ),
        node(
            "g",
            "frame",
            Some("p"),
            json!({ "layout": "grid", "padding": 0, "sw": "fill", "sh": "hug", "w": 999, "h": 999 }),
        ),
        node(
            "t",
            "text",
            Some("g"),
            json!({ "text": "aa bb cc", "fontSize": 10, "sw": "fill", "sh": "hug" }),
        ),
    ];
    assert_box("p", rect_of(&nodes, "p"), 0.0, 0.0, 25.0, 24.0);
    assert_box("g", rect_of(&nodes, "g"), 0.0, 0.0, 25.0, 24.0);
    assert_box("t", rect_of(&nodes, "t"), 0.0, 0.0, 25.0, 24.0);
}

#[test]
fn a_hug_grid_inside_a_hug_row_gives_the_row_its_size() {
    // The row hugs a grid that is 26 by 16 (a 20 by 10 child and padding 3), plus its own padding 2: 30 by 20.
    let nodes = [
        node(
            "r",
            "frame",
            None,
            json!({ "layout": "row", "padding": 2, "gap": 0, "sw": "hug", "sh": "hug" }),
        ),
        node(
            "g",
            "frame",
            Some("r"),
            json!({ "layout": "grid", "padding": 3, "sw": "hug", "sh": "hug", "w": 999, "h": 999 }),
        ),
        node("a", "rect", Some("g"), rect(20, 10)),
    ];
    assert_box("r", rect_of(&nodes, "r"), 0.0, 0.0, 30.0, 20.0);
    assert_box("g", rect_of(&nodes, "g"), 2.0, 2.0, 26.0, 16.0);
    assert_box("a", rect_of(&nodes, "a"), 5.0, 5.0, 20.0, 10.0);
}

#[test]
fn a_hug_grid_inside_a_hug_grid_is_sized_from_the_inside_out() {
    // The inner grid hugs its 20 by 10 child with padding 3: 26 by 16. The outer one hugs the inner one and adds its own
    // padding 4: 34 by 24, and the inner grid sits at (4, 4).
    let nodes = [
        node(
            "g",
            "frame",
            None,
            json!({ "layout": "grid", "padding": 4, "sw": "hug", "sh": "hug", "w": 999, "h": 999 }),
        ),
        node(
            "i",
            "frame",
            Some("g"),
            json!({ "layout": "grid", "padding": 3, "sw": "hug", "sh": "hug", "w": 999, "h": 999 }),
        ),
        node("a", "rect", Some("i"), rect(20, 10)),
    ];
    assert_box("g", rect_of(&nodes, "g"), 0.0, 0.0, 34.0, 24.0);
    assert_box("i", rect_of(&nodes, "i"), 4.0, 4.0, 26.0, 16.0);
    assert_box("a", rect_of(&nodes, "a"), 7.0, 7.0, 20.0, 10.0);
}

#[test]
fn a_child_smaller_than_the_track_of_a_hug_frame_is_placed_by_justify_and_align() {
    // The hug column is as wide as `a` (50). `b` is 30 wide in the same column of the next row; justify end puts it at
    // 50 - 30 = 20.
    let nodes = grid(
        json!({ "sw": "hug", "sh": "hug", "justify": "end" }),
        &[("a", "rect", rect(50, 10)), ("b", "rect", rect(30, 10))],
    );
    assert_box("g", rect_of(&nodes, "g"), 0.0, 0.0, 50.0, 20.0);
    assert_box("b", rect_of(&nodes, "b"), 20.0, 10.0, 30.0, 10.0);
}

#[test]
fn an_absolute_child_adds_nothing_to_a_hug_frame() {
    // `x` is absolute, 200 by 200, and takes no cell: the frame is as large as `a` alone.
    let nodes = grid(
        json!({ "sw": "hug", "sh": "hug" }),
        &[
            ("a", "rect", rect(40, 10)),
            (
                "x",
                "rect",
                json!({ "absolute": true, "x": 5, "y": 5, "w": 200, "h": 200 }),
            ),
        ],
    );
    assert_box("g", rect_of(&nodes, "g"), 0.0, 0.0, 40.0, 10.0);
    assert_box("x", rect_of(&nodes, "x"), 5.0, 5.0, 200.0, 200.0);
}

#[test]
fn a_fill_child_in_an_implicit_hug_row_of_a_fixed_frame_keeps_its_own_height() {
    // Rule G6 (b) on the vertical axis: the rows past the explicit ones are hug, so a child that is fill on the height keeps
    // its stored 20 and the frame's 200 is not shared with it.
    let nodes = grid(
        json!({ "w": 100, "h": 200 }),
        &[("a", "rect", json!({ "sw": "fill", "sh": "fill", "h": 20 }))],
    );
    assert_box("a", rect_of(&nodes, "a"), 0.0, 0.0, 100.0, 20.0);
}
