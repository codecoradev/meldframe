//! Grid layout core, spans over hug tracks (E3.6 slice 2b, `docs/grid-layout.md` section 5.1 step 2): a child that covers
//! two or more tracks raises the hug tracks it crosses, shortest spans first. Every expected number is worked out by hand
//! in the comments. One hug track under a span takes the whole extra (the case the contract promises); two or more hug
//! tracks follow the simple rule of the note, which is outside the promise (section 5.5) and has the finding
//! `span_over_hug`.

// Under WASM the same tests run through wasm-bindgen-test (`just wasm-test`).
#[cfg(target_arch = "wasm32")]
use wasm_bindgen_test::wasm_bindgen_test as test;

mod common;

use common::{assert_box, node, rect_of};
use meldframe_protocol::Node;
use serde_json::{Value, json};

/// A grid frame `g` of 500 by 500, no padding, with `frame` merged over that and `kids` as `(id, fields)` in sibling order
/// (the position is the id, so a list is in the order given).
fn grid(frame: Value, kids: &[(&str, Value)]) -> Vec<Node> {
    let mut f = json!({ "layout": "grid", "padding": 0, "gap": 0, "w": 500, "h": 500 });
    f.as_object_mut()
        .unwrap()
        .extend(frame.as_object().unwrap().clone());
    let mut nodes = vec![node("g", "frame", None, f)];
    for (id, fields) in kids {
        let mut k = json!({ "pos": id, "h": 10 });
        k.as_object_mut()
            .unwrap()
            .extend(fields.as_object().unwrap().clone());
        nodes.push(node(id, "rect", Some("g"), k));
    }
    nodes
}

#[test]
fn one_hug_column_under_a_span_takes_the_whole_extra() {
    // Columns hug and fixed 40, gap 10. `a` spans both and is 100 wide. Nothing starts in the hug column alone, so it is 0
    // before the span. The span covers 0 + 10 + 40 = 50, so `a` asks for 100 - 50 = 50 and the hug column takes all of it.
    // `b` is in the fixed column of the next row.
    let nodes = grid(
        json!({ "gap": 10, "columns": [{ "kind": "hug" }, { "kind": "fixed", "size": 40 }] }),
        &[
            ("a", json!({ "w": 100, "cell": { "colSpan": 2 } })),
            ("b", json!({ "w": 5, "cell": { "col": 2, "row": 2 } })),
        ],
    );
    assert_box("a", rect_of(&nodes, "a"), 0.0, 0.0, 100.0, 10.0);
    // The hug column is 50 wide, so the fixed one starts at 50 + 10.
    assert_box("b", rect_of(&nodes, "b"), 60.0, 20.0, 5.0, 10.0);
}

#[test]
fn a_span_that_already_fits_adds_nothing() {
    // The hug column is 80 wide because of `a`. `b` spans it and a fixed 40 column (80 + 40 = 120 and no gap) and is 100
    // wide: it asks for max(0, 100 - 120) = 0.
    let nodes = grid(
        json!({ "columns": [{ "kind": "hug" }, { "kind": "fixed", "size": 40 }] }),
        &[
            ("a", json!({ "w": 80 })),
            (
                "b",
                json!({ "w": 100, "cell": { "col": 1, "row": 2, "colSpan": 2 } }),
            ),
            ("c", json!({ "w": 5, "cell": { "col": 2, "row": 3 } })),
        ],
    );
    assert_box("c", rect_of(&nodes, "c"), 80.0, 20.0, 5.0, 10.0);
}

#[test]
fn a_fixed_column_in_the_span_counts_with_the_gap_before_the_extra_is_asked() {
    // Columns fixed 20, hug and fixed 1, gap 5. `a` spans the first two and is 100 wide: 20 + 5 + 0 = 25 is covered, so the
    // hug column takes 75 and `a` is exactly as wide as its span. `z` in the last column starts after 20 + 5 + 75 + 5.
    let nodes = grid(
        json!({
            "gap": 5,
            "columns": [{ "kind": "fixed", "size": 20 }, { "kind": "hug" }, { "kind": "fixed", "size": 1 }]
        }),
        &[
            ("a", json!({ "w": 100, "cell": { "colSpan": 2 } })),
            ("z", json!({ "w": 1, "cell": { "col": 3, "row": 2 } })),
        ],
    );
    assert_box("z", rect_of(&nodes, "z"), 105.0, 15.0, 1.0, 10.0);
}

#[test]
fn a_fill_child_in_a_span_over_a_hug_track_counts_at_its_stored_width() {
    // `a` is fill on the width with a stored 100 and spans a hug and a fixed 40 column (gap 10): rule G6 (b) keeps it at
    // 100, so the hug column takes 100 - 50 = 50, as for a fixed child.
    let nodes = grid(
        json!({ "gap": 10, "columns": [{ "kind": "hug" }, { "kind": "fixed", "size": 40 }] }),
        &[
            (
                "a",
                json!({ "sw": "fill", "w": 100, "cell": { "colSpan": 2 } }),
            ),
            ("b", json!({ "w": 5, "cell": { "col": 2, "row": 2 } })),
        ],
    );
    assert_box("a", rect_of(&nodes, "a"), 0.0, 0.0, 100.0, 10.0);
    assert_box("b", rect_of(&nodes, "b"), 60.0, 20.0, 5.0, 10.0);
}

#[test]
fn the_margins_of_a_spanning_child_are_part_of_what_it_asks_for() {
    // `a` is 60 wide with margins 10 and 10: outer 80, over two hug columns with nothing else in them, gap 0. Each takes
    // 40. A fixed column of 1 follows them and `z` in it starts where they end: at 80.
    let nodes = grid(
        json!({ "columns": [{ "kind": "hug" }, { "kind": "hug" }, { "kind": "fixed", "size": 1 }] }),
        &[
            (
                "a",
                json!({ "w": 60, "marL": 10, "marR": 10, "cell": { "colSpan": 2 } }),
            ),
            ("z", json!({ "w": 1, "cell": { "col": 3, "row": 2 } })),
        ],
    );
    assert_box("a", rect_of(&nodes, "a"), 10.0, 0.0, 60.0, 10.0);
    assert_box("z", rect_of(&nodes, "z"), 80.0, 10.0, 1.0, 10.0);
}

#[test]
fn two_hug_columns_with_a_child_of_their_own_only_the_empty_one_grows_first() {
    // The rule of the note (outside the promise): `a` (30) is alone in column 1, column 2 has no single child. `s` spans
    // both and is 100 wide, so it asks for 100 - 30 = 70. Column 1 has a limit (30, its largest single contribution) and
    // cannot grow; column 2 has none and takes all 70. The frame justifies to the end, so `p` (0 wide, in column 1) sits at
    // the end of that column, 30, and `z` in the fixed column after them at 30 + 70 = 100.
    let nodes = grid(
        json!({
            "justify": "end",
            "columns": [{ "kind": "hug" }, { "kind": "hug" }, { "kind": "fixed", "size": 1 }]
        }),
        &[
            ("a", json!({ "w": 30 })),
            (
                "s",
                json!({ "w": 100, "cell": { "col": 1, "row": 2, "colSpan": 2 } }),
            ),
            ("p", json!({ "w": 0, "cell": { "col": 1, "row": 3 } })),
            ("z", json!({ "w": 1, "cell": { "col": 3, "row": 3 } })),
        ],
    );
    assert_box("p", rect_of(&nodes, "p"), 30.0, 20.0, 0.0, 10.0);
    assert_box("z", rect_of(&nodes, "z"), 100.0, 20.0, 1.0, 10.0);
}

#[test]
fn two_hug_columns_that_both_have_a_limit_share_the_extra_equally() {
    // Singles of 30 and 20, a span of 100: it asks for 100 - 50 = 50. Neither column can grow within its limit, so the
    // rest goes equally to both: 25 each, the columns are 55 and 45. `p`, 0 wide and justified to the end of column 1,
    // marks where it ends: 55.
    let nodes = grid(
        json!({ "justify": "end", "columns": [{ "kind": "hug" }, { "kind": "hug" }] }),
        &[
            ("a", json!({ "w": 30 })),
            ("b", json!({ "w": 20 })),
            (
                "s",
                json!({ "w": 100, "cell": { "col": 1, "row": 2, "colSpan": 2 } }),
            ),
            ("p", json!({ "w": 0, "cell": { "col": 1, "row": 3 } })),
            ("q", json!({ "w": 0, "cell": { "col": 2, "row": 3 } })),
        ],
    );
    assert_box("p", rect_of(&nodes, "p"), 55.0, 20.0, 0.0, 10.0);
    assert_box("q", rect_of(&nodes, "q"), 100.0, 20.0, 0.0, 10.0);
}

#[test]
fn shorter_spans_are_taken_before_longer_ones() {
    // Three hug columns, each with a 0 wide child of its own (so each has a limit of 0). `p` spans columns 1 and 2 (60
    // wide): they hold 0, so each takes 30. Then `q` spans all three (120 wide), which hold 60, so it asks for 60 and each
    // takes 20: the columns are 50, 50 and 20. Longest first would give 40, 40 and 40. The 0 wide probes are justified to
    // the end of their columns: 50, 100 and 120.
    let nodes = grid(
        json!({ "justify": "end", "columns": [{ "kind": "hug" }, { "kind": "hug" }, { "kind": "hug" }] }),
        &[
            (
                "q",
                json!({ "w": 120, "cell": { "col": 1, "row": 1, "colSpan": 3 } }),
            ),
            (
                "p",
                json!({ "w": 60, "cell": { "col": 1, "row": 2, "colSpan": 2 } }),
            ),
            ("x", json!({ "w": 0, "cell": { "col": 1, "row": 3 } })),
            ("y", json!({ "w": 0, "cell": { "col": 2, "row": 3 } })),
            ("z", json!({ "w": 0, "cell": { "col": 3, "row": 3 } })),
        ],
    );
    assert_box("x", rect_of(&nodes, "x"), 50.0, 20.0, 0.0, 10.0);
    assert_box("y", rect_of(&nodes, "y"), 100.0, 20.0, 0.0, 10.0);
    assert_box("z", rect_of(&nodes, "z"), 120.0, 20.0, 0.0, 10.0);
}

#[test]
fn children_of_one_span_grow_a_column_by_the_largest_ask_not_the_sum() {
    // Two children span the same two hug columns, 60 and 80 wide, nothing else in them. One would give 30 and 30, the
    // other 40 and 40: each column grows by the largest, 40, not by 70, so `z` in the fixed column after them is at 80.
    let nodes = grid(
        json!({ "columns": [{ "kind": "hug" }, { "kind": "hug" }, { "kind": "fixed", "size": 1 }] }),
        &[
            (
                "p",
                json!({ "w": 60, "cell": { "col": 1, "row": 1, "colSpan": 2 } }),
            ),
            (
                "q",
                json!({ "w": 80, "cell": { "col": 1, "row": 2, "colSpan": 2 } }),
            ),
            ("z", json!({ "w": 1, "cell": { "col": 3, "row": 3 } })),
        ],
    );
    assert_box("z", rect_of(&nodes, "z"), 80.0, 20.0, 1.0, 10.0);
}

#[test]
fn a_child_that_crosses_a_fill_column_asks_nothing_of_the_hug_column() {
    // Columns hug and fill; `a` spans both and is 200 wide. CSS leaves it to the flexible track, so the hug column stays 0
    // and the fill column takes the whole 300 (gap 0): `b` in the second column starts at 0.
    let nodes = grid(
        json!({ "w": 300, "columns": [{ "kind": "hug" }, { "kind": "fill" }] }),
        &[
            ("a", json!({ "w": 200, "cell": { "colSpan": 2 } })),
            ("b", json!({ "sw": "fill", "cell": { "col": 2, "row": 2 } })),
        ],
    );
    assert_box("b", rect_of(&nodes, "b"), 0.0, 10.0, 300.0, 10.0);
}

#[test]
fn a_span_over_fixed_columns_only_changes_nothing() {
    // No hug track to grow: a child wider than its span overflows it and no column moves.
    let nodes = grid(
        json!({ "columns": [{ "kind": "fixed", "size": 20 }, { "kind": "fixed", "size": 20 }] }),
        &[
            ("a", json!({ "w": 100, "cell": { "colSpan": 2 } })),
            ("b", json!({ "w": 5, "cell": { "col": 2, "row": 2 } })),
        ],
    );
    assert_box("a", rect_of(&nodes, "a"), 0.0, 0.0, 100.0, 10.0);
    assert_box("b", rect_of(&nodes, "b"), 20.0, 10.0, 5.0, 10.0);
}

#[test]
fn a_row_span_over_the_implicit_hug_rows_works_the_same_way_on_heights() {
    // One column, no rows: the rows the children reach are hug. `t` is 60 high and spans rows 1 and 2 (gap 10); the rows
    // hold 0 + 10 between them, so it asks for 50 and, with no single child in either row, each takes 25: the rows are 25
    // and 25, and `u` in row 3 starts at 25 + 10 + 25 + 10 = 70.
    let nodes = grid(
        json!({ "gap": 10 }),
        &[
            (
                "t",
                json!({ "w": 5, "h": 60, "cell": { "col": 1, "row": 1, "rowSpan": 2 } }),
            ),
            (
                "u",
                json!({ "w": 5, "h": 5, "cell": { "col": 1, "row": 3 } }),
            ),
        ],
    );
    assert_box("t", rect_of(&nodes, "t"), 0.0, 0.0, 5.0, 60.0);
    assert_box("u", rect_of(&nodes, "u"), 0.0, 70.0, 5.0, 5.0);
}

#[test]
fn a_row_span_asks_for_the_height_the_wrapped_text_has() {
    // The stub: 5 px a character, 12 a line at font size 10. A fill column 25 wide; the text "aa bb cc dd" breaks into
    // "aa bb" and "cc dd" (two lines, 24 high) and spans two hug rows (gap 6), which hold 0 + 6, so it asks for 18 and each
    // takes 9. `r` in row 3 starts at 9 + 6 + 9 + 6 = 30.
    let nodes = [
        node(
            "g",
            "frame",
            None,
            json!({ "layout": "grid", "padding": 0, "gap": 6, "w": 25, "h": 200 }),
        ),
        node(
            "t",
            "text",
            Some("g"),
            json!({
                "pos": "a", "text": "aa bb cc dd", "fontSize": 10, "sw": "fill", "sh": "hug",
                "cell": { "col": 1, "row": 1, "rowSpan": 2 }
            }),
        ),
        node(
            "r",
            "rect",
            Some("g"),
            json!({ "pos": "b", "sw": "fill", "h": 4, "cell": { "col": 1, "row": 3 } }),
        ),
    ];
    assert_box("t", rect_of(&nodes, "t"), 0.0, 0.0, 25.0, 24.0);
    assert_box("r", rect_of(&nodes, "r"), 0.0, 30.0, 25.0, 4.0);
}
