//! Grid layout core, findings (E3.6 slice 2a, `docs/grid-layout.md` section 5.6): `overflow`, `zero_fill` and
//! `grid_cell_outside`. They only report; the layout of a grid is the same with or without them. The findings of hug are
//! in `layout_grid_hug_findings.rs`.

// Under WASM the same tests run through wasm-bindgen-test (`just wasm-test`).
#[cfg(target_arch = "wasm32")]
use wasm_bindgen_test::wasm_bindgen_test as test;

mod common;

use common::node;
use meldframe_layout::{StubMeasurer, layout_findings};
use meldframe_protocol::Node;
use serde_json::{Value, json};

fn codes(nodes: &[Node]) -> Vec<(String, &'static str)> {
    layout_findings(nodes, &StubMeasurer)
        .into_iter()
        .map(|f| (f.id, f.code))
        .collect()
}

/// A grid frame `g`, 200 by 100, no padding and no gap, with the `frame` fields on top, and `kids` as (id, fields).
fn grid(frame: Value, kids: &[(&str, Value)]) -> Vec<Node> {
    let mut f = json!({ "layout": "grid", "w": 200, "h": 100, "padding": 0, "gap": 0 });
    f.as_object_mut()
        .unwrap()
        .extend(frame.as_object().unwrap().clone());
    let mut nodes = vec![node("g", "frame", None, f)];
    for (i, (id, fields)) in kids.iter().enumerate() {
        let mut k = json!({ "pos": format!("{}", (b'a' + i as u8) as char), "w": 10, "h": 10 });
        k.as_object_mut()
            .unwrap()
            .extend(fields.as_object().unwrap().clone());
        nodes.push(node(id, "rect", Some("g"), k));
    }
    nodes
}

fn overflow_axes(nodes: &[Node]) -> Vec<String> {
    layout_findings(nodes, &StubMeasurer)
        .into_iter()
        .filter(|f| f.code == "overflow")
        .map(|f| f.message)
        .collect()
}

#[test]
fn tracks_wider_than_a_fixed_frame_overflow_it_along_that_axis() {
    // 150 + 150 across in a content box of 200: the tracks need 300.
    let nodes = grid(
        json!({ "columns": [{ "kind": "fixed", "size": 150 }, { "kind": "fixed", "size": 150 }] }),
        &[("a", json!({}))],
    );
    assert_eq!(codes(&nodes), [("g".to_string(), "overflow")]);
    let msg = &overflow_axes(&nodes)[0];
    assert!(
        msg.contains("300") && msg.contains("200") && msg.contains("horizontal"),
        "{msg}"
    );
    // Down: 60 + 60 and a gap of 0 in 100.
    let tall = grid(
        json!({ "rows": [{ "kind": "fixed", "size": 60 }, { "kind": "fixed", "size": 60 }] }),
        &[("a", json!({}))],
    );
    assert!(overflow_axes(&tall)[0].contains("vertical"));
}

#[test]
fn tracks_that_just_fit_do_not_overflow_and_the_gaps_count() {
    let fits = grid(
        json!({ "columns": [{ "kind": "fixed", "size": 100 }, { "kind": "fixed", "size": 100 }] }),
        &[("a", json!({}))],
    );
    assert!(codes(&fits).is_empty());
    // One gap of 8 more than the room.
    let over = grid(
        json!({ "gap": 8, "columns": [{ "kind": "fixed", "size": 100 }, { "kind": "fixed", "size": 100 }] }),
        &[("a", json!({}))],
    );
    assert_eq!(codes(&over), [("g".to_string(), "overflow")]);
}

#[test]
fn padding_takes_room_from_the_content_box() {
    // The content box is 200 - 20 = 180, the tracks need 200.
    let nodes = grid(
        json!({ "padding": 10, "columns": [{ "kind": "fixed", "size": 200 }] }),
        &[("a", json!({}))],
    );
    assert_eq!(codes(&nodes), [("g".to_string(), "overflow")]);
}

#[test]
fn a_frame_that_hugs_an_axis_is_not_reported_as_overflowing_it() {
    let nodes = grid(
        json!({ "sw": "hug", "columns": [{ "kind": "fixed", "size": 300 }] }),
        &[("a", json!({}))],
    );
    assert!(codes(&nodes).is_empty());
}

#[test]
fn a_fill_track_that_resolves_to_nothing_is_reported_with_the_fill_child_in_it() {
    // A fixed column of 200 uses all the room: the fill column is 0 wide, and `b` fills it.
    let nodes = grid(
        json!({ "columns": [{ "kind": "fixed", "size": 200 }, { "kind": "fill" }] }),
        &[("a", json!({})), ("b", json!({ "sw": "fill" }))],
    );
    assert_eq!(
        codes(&nodes),
        [
            ("g".to_string(), "zero_fill"),
            ("b".to_string(), "zero_fill")
        ]
    );
    let f = &layout_findings(&nodes, &StubMeasurer)[0];
    assert!(f.message.contains("column 2"), "{}", f.message);
}

#[test]
fn a_fill_row_that_resolves_to_nothing_is_reported() {
    let nodes = grid(
        json!({ "rows": [{ "kind": "fixed", "size": 100 }, { "kind": "fill" }] }),
        &[("a", json!({})), ("b", json!({ "sh": "fill" }))],
    );
    assert_eq!(
        codes(&nodes),
        [
            ("g".to_string(), "zero_fill"),
            ("b".to_string(), "zero_fill")
        ]
    );
}

#[test]
fn a_fill_child_that_a_hug_track_does_not_stretch_is_not_a_zero_fill() {
    // The child is fill on the width in a hug column: it keeps its own width, 0 here, and no fill resolved to nothing. What
    // is reported is the fill that was not stretched (G6 b), once, and not as a zero fill.
    let nodes = grid(
        json!({ "columns": [{ "kind": "hug" }] }),
        &[("a", json!({ "sw": "fill", "w": 0 }))],
    );
    assert_eq!(codes(&nodes), [("a".to_string(), "fill_under_hug")]);
}

#[test]
fn a_cell_past_the_last_column_is_reported_on_the_child() {
    let nodes = grid(
        json!({ "columns": [{ "kind": "fill" }, { "kind": "fill" }, { "kind": "fill" }] }),
        &[
            ("a", json!({ "cell": { "col": 3, "row": 1, "colSpan": 2 } })),
            ("b", json!({ "cell": { "col": 4, "row": 1 } })),
            ("c", json!({ "cell": { "col": 2, "row": 1, "colSpan": 2 } })),
            ("d", json!({})),
        ],
    );
    // `c` ends exactly at the last column and `d` has no cell: only `a` and `b` reach past it.
    assert_eq!(
        codes(&nodes),
        [
            ("a".to_string(), "grid_cell_outside"),
            ("b".to_string(), "grid_cell_outside")
        ]
    );
}

#[test]
fn a_grid_with_no_columns_has_one_column_for_the_outside_rule() {
    let nodes = grid(
        json!({}),
        &[
            ("a", json!({ "cell": { "col": 1, "row": 1 } })),
            ("b", json!({ "cell": { "col": 2, "row": 1 } })),
        ],
    );
    assert_eq!(codes(&nodes), [("b".to_string(), "grid_cell_outside")]);
}

#[test]
fn a_cell_on_a_child_of_a_frame_that_is_not_a_grid_is_not_a_finding() {
    // The fields are kept on purpose when a frame stops being a grid (docs/grid-layout.md 4.1).
    let mut nodes = grid(
        json!({ "columns": [{ "kind": "fill" }] }),
        &[("a", json!({ "cell": { "col": 4, "row": 1 } }))],
    );
    nodes[0] = node(
        "g",
        "frame",
        None,
        json!({ "layout": "column", "w": 200, "h": 100, "padding": 0, "gap": 0 }),
    );
    assert!(codes(&nodes).is_empty());
}

#[test]
fn a_hug_text_among_the_children_leaves_the_frame_out_of_the_size_rules_but_not_the_cell_rule() {
    // The tracks overflow, but a hug text's size is the caller's measurer's, so the size rules skip this frame. The cell
    // that reaches past the last column is a fact of the model and is still reported.
    let mut nodes = grid(
        json!({ "columns": [{ "kind": "fixed", "size": 300 }] }),
        &[("b", json!({ "cell": { "col": 2, "row": 1 } }))],
    );
    nodes.push(node(
        "t",
        "text",
        Some("g"),
        json!({ "pos": "z", "text": "hi", "fontSize": 10, "sw": "hug", "sh": "hug" }),
    ));
    assert_eq!(codes(&nodes), [("b".to_string(), "grid_cell_outside")]);
}

#[test]
fn a_fill_child_in_a_fixed_track_of_a_hug_grid_is_not_a_fill_under_hug() {
    // A row would report this child (its parent hugs). In a grid the rule is about the span of the child (G6 b): a fixed
    // track gives a stretch its size, so there is nothing to report. `layout_grid_hug_findings.rs` has the spans that
    // hold a hug track.
    let nodes = grid(
        json!({ "sw": "hug", "columns": [{ "kind": "fixed", "size": 100 }] }),
        &[("a", json!({ "sw": "fill" }))],
    );
    assert!(codes(&nodes).is_empty());
}

#[test]
fn a_grid_smaller_than_its_padding_is_still_reported() {
    let nodes = grid(json!({ "w": 10, "padding": 16 }), &[]);
    assert!(codes(&nodes).contains(&("g".to_string(), "smaller_than_padding")));
}
