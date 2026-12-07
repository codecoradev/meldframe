//! Grid layout core, the place of a child in its cell (E3.6 slice 2a, `docs/grid-layout.md` section 5.1, steps 3, 6 and
//! 7): `justify` and `align`, margins, a child larger than its cell, absolute children, tracks wider than a fixed frame
//! and a fill track at zero. Every expected number is worked out by hand in the comments.

// Under WASM the same tests run through wasm-bindgen-test (`just wasm-test`).
#[cfg(target_arch = "wasm32")]
use wasm_bindgen_test::wasm_bindgen_test as test;

mod common;

use common::{assert_box, node, rect_of};
use meldframe_layout::{StubMeasurer, compute_rects};
use meldframe_protocol::Node;
use serde_json::{Value, json};

/// A grid frame of one fixed column of 100 and one fixed row of 50 (no gap, no padding), with the `frame` fields on top,
/// and a child `a` with the `kid` fields.
fn cell(frame: Value, kid: Value) -> Vec<Node> {
    let mut f = json!({
        "layout": "grid", "padding": 0, "gap": 0, "w": 200, "h": 100,
        "columns": [{ "kind": "fixed", "size": 100 }],
        "rows": [{ "kind": "fixed", "size": 50 }]
    });
    f.as_object_mut()
        .unwrap()
        .extend(frame.as_object().unwrap().clone());
    vec![
        node("g", "frame", None, f),
        node("a", "rect", Some("g"), kid),
    ]
}

#[test]
fn the_nine_places_of_a_40_by_20_child_in_a_100_by_50_cell() {
    // Free room: 60 across and 30 down. Start 0, center half, end all of it.
    let xs = [("start", 0.0), ("center", 30.0), ("end", 60.0)];
    let ys = [("start", 0.0), ("center", 15.0), ("end", 30.0)];
    for (j, x) in xs {
        for (a, y) in ys {
            let nodes = cell(
                json!({ "justify": j, "align": a }),
                json!({ "w": 40, "h": 20 }),
            );
            assert_box(
                &format!("justify {j}, align {a}"),
                rect_of(&nodes, "a"),
                x,
                y,
                40.0,
                20.0,
            );
        }
    }
}

#[test]
fn justify_between_has_no_meaning_in_a_grid_and_counts_as_start() {
    let nodes = cell(json!({ "justify": "between" }), json!({ "w": 40, "h": 20 }));
    assert_box("a", rect_of(&nodes, "a"), 0.0, 0.0, 40.0, 20.0);
}

#[test]
fn margins_are_inside_the_cell_and_the_free_room_is_what_they_leave() {
    // Margins: left 5, right 15, top 2, bottom 8. The margin box is 60 by 30, so the free room is 40 across and 20 down.
    let kid = json!({ "w": 40, "h": 20, "marL": 5, "marR": 15, "marT": 2, "marB": 8 });
    let start = cell(json!({}), kid.clone());
    assert_box("start", rect_of(&start, "a"), 5.0, 2.0, 40.0, 20.0);
    let center = cell(
        json!({ "justify": "center", "align": "center" }),
        kid.clone(),
    );
    assert_box("center", rect_of(&center, "a"), 25.0, 12.0, 40.0, 20.0);
    let end = cell(json!({ "justify": "end", "align": "end" }), kid);
    assert_box("end", rect_of(&end, "a"), 45.0, 22.0, 40.0, 20.0);
}

#[test]
fn a_child_larger_than_its_cell_starts_at_the_cell_edge_on_every_alignment() {
    // 150 by 80 in 100 by 50: nothing is free, so center and end clamp at the start edge (CSS `safe`), margin included.
    for place in ["start", "center", "end"] {
        let nodes = cell(
            json!({ "justify": place, "align": place }),
            json!({ "w": 150, "h": 80, "marL": 5, "marT": 3 }),
        );
        assert_box(place, rect_of(&nodes, "a"), 5.0, 3.0, 150.0, 80.0);
    }
}

#[test]
fn a_fill_child_takes_its_cell_inside_its_margins_whatever_the_alignment() {
    // Margins 10 and 20 across, 4 and 6 down: 70 by 40, at (10, 4).
    let nodes = cell(
        json!({ "justify": "end", "align": "center" }),
        json!({ "sw": "fill", "sh": "fill", "marL": 10, "marR": 20, "marT": 4, "marB": 6 }),
    );
    assert_box("a", rect_of(&nodes, "a"), 10.0, 4.0, 70.0, 40.0);
}

#[test]
fn a_fill_child_whose_margins_are_larger_than_its_cell_is_zero_wide_not_negative() {
    let nodes = cell(
        json!({}),
        json!({ "sw": "fill", "h": 10, "marL": 60, "marR": 60 }),
    );
    assert_box("a", rect_of(&nodes, "a"), 60.0, 0.0, 0.0, 10.0);
}

#[test]
fn an_absolute_child_takes_no_cell_and_no_gap_and_sits_at_its_own_offset() {
    // `p` comes first in sibling order but is absolute: `a` takes the first cell, `b` the second. `p` is at its own
    // (30, 40) inside the frame, which is at (10, 20) in the file; padding does not move it.
    let nodes = [
        node(
            "g",
            "frame",
            None,
            json!({
                "layout": "grid", "x": 10, "y": 20, "padding": 16, "gap": 8, "w": 300, "h": 100,
                "columns": [{ "kind": "fixed", "size": 50 }, { "kind": "fixed", "size": 50 }]
            }),
        ),
        node(
            "p",
            "rect",
            Some("g"),
            json!({ "pos": "a", "absolute": true, "x": 30, "y": 40, "w": 5, "h": 5 }),
        ),
        node(
            "a",
            "rect",
            Some("g"),
            json!({ "pos": "b", "w": 10, "h": 10 }),
        ),
        node(
            "b",
            "rect",
            Some("g"),
            json!({ "pos": "c", "w": 10, "h": 10 }),
        ),
    ];
    assert_box("p", rect_of(&nodes, "p"), 40.0, 60.0, 5.0, 5.0);
    assert_box("a", rect_of(&nodes, "a"), 26.0, 36.0, 10.0, 10.0);
    // One gap of 8 after the first column: 10 + 16 + 50 + 8.
    assert_box("b", rect_of(&nodes, "b"), 84.0, 36.0, 10.0, 10.0);
    // The drawing order stays the sibling order: the absolute child first.
    let order: Vec<String> = compute_rects(&nodes, &StubMeasurer)
        .into_iter()
        .map(|(id, _)| id)
        .collect();
    assert_eq!(order, ["g", "p", "a", "b"]);
}

#[test]
fn fixed_tracks_wider_than_the_frame_overflow_it_on_the_right_and_the_bottom() {
    // Two fixed columns of 200 in a frame 300 wide, gap 8: the second starts at 208 and ends at 408. Tracks never shrink.
    let nodes = [
        node(
            "g",
            "frame",
            None,
            json!({
                "layout": "grid", "padding": 0, "gap": 8, "w": 300, "h": 40,
                "columns": [{ "kind": "fixed", "size": 200 }, { "kind": "fixed", "size": 200 }],
                "rows": [{ "kind": "fixed", "size": 60 }, { "kind": "fixed", "size": 60 }]
            }),
        ),
        node(
            "a",
            "rect",
            Some("g"),
            json!({ "sw": "fill", "sh": "fill" }),
        ),
        node(
            "b",
            "rect",
            Some("g"),
            json!({ "sw": "fill", "sh": "fill" }),
        ),
        node(
            "c",
            "rect",
            Some("g"),
            json!({ "sw": "fill", "sh": "fill" }),
        ),
    ];
    assert_box("a", rect_of(&nodes, "a"), 0.0, 0.0, 200.0, 60.0);
    assert_box("b", rect_of(&nodes, "b"), 208.0, 0.0, 200.0, 60.0);
    // The second row starts at 60 + 8, below the frame's own 40.
    assert_box("c", rect_of(&nodes, "c"), 0.0, 68.0, 200.0, 60.0);
}

#[test]
fn fill_tracks_go_to_zero_when_the_fixed_ones_use_all_the_room() {
    // A fixed column of 400 in a frame of 300 leaves nothing: the fill column is 0 wide at 400 + 10, a fixed column of
    // 50 follows it, and a fill child in the fill column is 0 wide, not negative, even with margins.
    let nodes = [
        node(
            "g",
            "frame",
            None,
            json!({
                "layout": "grid", "padding": 0, "gap": 10, "w": 300, "h": 100,
                "columns": [
                    { "kind": "fixed", "size": 400 },
                    { "kind": "fill" },
                    { "kind": "fixed", "size": 50 }
                ]
            }),
        ),
        node(
            "a",
            "rect",
            Some("g"),
            json!({ "pos": "a", "sw": "fill", "h": 10 }),
        ),
        node(
            "b",
            "rect",
            Some("g"),
            json!({ "pos": "b", "sw": "fill", "h": 10, "marL": 5, "marR": 5 }),
        ),
        node(
            "c",
            "rect",
            Some("g"),
            json!({ "pos": "c", "sw": "fill", "h": 10 }),
        ),
    ];
    assert_box("b", rect_of(&nodes, "b"), 415.0, 0.0, 0.0, 10.0);
    // The track is 0 wide, not negative: the next one starts at 410 + 0 + 10.
    assert_box("c", rect_of(&nodes, "c"), 420.0, 0.0, 50.0, 10.0);
}

#[test]
fn a_hug_text_in_a_fill_column_wraps_at_the_column_width_and_sets_the_row_height() {
    // The stub measures 5 px a character and 12 px a line at font size 10. The frame is 25 wide inside, one fill column,
    // so "aa bb cc" breaks into "aa bb" and "cc": two lines, 24 high. The next child starts below it, after the gap 6.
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
            json!({ "pos": "a", "text": "aa bb cc", "fontSize": 10, "sw": "fill", "sh": "hug" }),
        ),
        node(
            "b",
            "rect",
            Some("g"),
            json!({ "pos": "b", "sw": "fill", "h": 10 }),
        ),
    ];
    assert_box("t", rect_of(&nodes, "t"), 0.0, 0.0, 25.0, 24.0);
    assert_box("b", rect_of(&nodes, "b"), 0.0, 30.0, 25.0, 10.0);
}
