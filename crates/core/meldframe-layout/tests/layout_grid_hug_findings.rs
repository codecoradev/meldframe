//! Grid layout core, the findings of hug (E3.6 slice 2b, `docs/grid-layout.md` section 5.6): `fill_track_under_hug` and
//! `fill_under_hug` (rule G6 a and b) and `span_over_hug` (section 5.5). They only report; the boxes are the same with or
//! without them (`layout_grid_hug.rs` and `layout_grid_spans.rs` hold the boxes).

// Under WASM the same tests run through wasm-bindgen-test (`just wasm-test`).
#[cfg(target_arch = "wasm32")]
use wasm_bindgen_test::wasm_bindgen_test as test;

mod common;

use common::node;
use meldframe_layout::{LayoutFinding, StubMeasurer, layout_findings};
use meldframe_protocol::Node;
use serde_json::{Value, json};

/// The findings of the three codes of this slice, as (node id, code), sorted.
fn hug_codes(nodes: &[Node]) -> Vec<(String, &'static str)> {
    let mut v: Vec<_> = findings(nodes)
        .into_iter()
        .filter(|f| ["fill_track_under_hug", "fill_under_hug", "span_over_hug"].contains(&f.code))
        .map(|f| (f.id, f.code))
        .collect();
    v.sort();
    v
}

fn findings(nodes: &[Node]) -> Vec<LayoutFinding> {
    layout_findings(nodes, &StubMeasurer)
}

fn only(nodes: &[Node], id: &str, code: &str) -> String {
    let mut found = findings(nodes)
        .into_iter()
        .filter(|f| f.id == id && f.code == code);
    let f = found.next().unwrap_or_else(|| panic!("no {code} on {id}"));
    assert!(found.next().is_none(), "{code} on {id} twice");
    f.message
}

fn pair(id: &str, code: &'static str) -> (String, &'static str) {
    (id.to_string(), code)
}

/// A grid frame `g`, 200 by 100, no padding and no gap, with the `frame` fields on top, and `kids` as (id, fields): rects
/// of 10 by 10 in sibling order.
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

fn fill_fixed_fill() -> Value {
    json!([{ "kind": "fill" }, { "kind": "fixed", "size": 20 }, { "kind": "fill" }])
}

#[test]
fn the_fill_columns_of_a_frame_that_hugs_its_width_are_reported_once_with_their_numbers() {
    let nodes = grid(json!({ "sw": "hug", "columns": fill_fixed_fill() }), &[]);
    assert_eq!(hug_codes(&nodes), [pair("g", "fill_track_under_hug")]);
    let m = only(&nodes, "g", "fill_track_under_hug");
    assert!(m.contains("columns 1, 3"), "{m}");
    assert!(m.contains("hug") && m.contains("width"), "{m}");
}

#[test]
fn one_fill_column_is_named_in_the_singular() {
    let nodes = grid(
        json!({ "sw": "hug", "columns": [{ "kind": "fixed", "size": 20 }, { "kind": "fill" }] }),
        &[],
    );
    let m = only(&nodes, "g", "fill_track_under_hug");
    assert!(m.contains("column 2 ") && !m.contains("columns"), "{m}");
}

#[test]
fn the_fill_rows_of_a_frame_that_hugs_its_height_are_reported_as_rows() {
    let nodes = grid(
        json!({ "sh": "hug", "rows": [{ "kind": "fill" }, { "kind": "hug" }] }),
        &[],
    );
    assert_eq!(hug_codes(&nodes), [pair("g", "fill_track_under_hug")]);
    let m = only(&nodes, "g", "fill_track_under_hug");
    assert!(m.contains("row 1") && m.contains("height"), "{m}");
}

#[test]
fn a_frame_that_hugs_both_axes_is_reported_for_each() {
    let nodes = grid(
        json!({
            "sw": "hug", "sh": "hug",
            "columns": [{ "kind": "fill" }], "rows": [{ "kind": "fill" }]
        }),
        &[],
    );
    let n = findings(&nodes)
        .iter()
        .filter(|f| f.code == "fill_track_under_hug")
        .count();
    assert_eq!(n, 2);
}

#[test]
fn a_fixed_frame_and_a_frame_with_no_fill_track_have_nothing_to_report() {
    // Fixed on both axes: fill tracks are what they should be. Hug, with fixed and hug tracks only: nothing is turned into
    // anything. The default column (no `columns` list) is not a track the file holds, so it is not named either.
    let fixed = grid(json!({ "columns": fill_fixed_fill() }), &[]);
    assert!(hug_codes(&fixed).is_empty());
    let none = grid(
        json!({ "sw": "hug", "sh": "hug", "columns": [{ "kind": "hug" }, { "kind": "fixed", "size": 5 }] }),
        &[],
    );
    assert!(hug_codes(&none).is_empty());
    let default = grid(json!({ "sw": "hug", "sh": "hug" }), &[]);
    assert!(hug_codes(&default).is_empty());
}

#[test]
fn a_fill_child_in_a_hug_column_is_reported_on_the_child_for_the_width() {
    let nodes = grid(
        json!({ "columns": [{ "kind": "hug" }, { "kind": "fill" }] }),
        &[("a", json!({ "sw": "fill" }))],
    );
    assert_eq!(hug_codes(&nodes), [pair("a", "fill_under_hug")]);
    let m = only(&nodes, "a", "fill_under_hug");
    assert!(
        m.contains("width") && m.contains("holds a hug track"),
        "{m}"
    );
}

#[test]
fn a_fill_child_in_a_fill_column_of_a_frame_that_hugs_is_reported_too() {
    // G6 (a) turns the column into a hug track, and G6 (b) keeps the fill child at its own size in it.
    let nodes = grid(
        json!({ "sw": "hug", "columns": [{ "kind": "fill" }] }),
        &[("a", json!({ "sw": "fill" }))],
    );
    assert_eq!(
        hug_codes(&nodes),
        [
            pair("a", "fill_under_hug"),
            pair("g", "fill_track_under_hug")
        ]
    );
    let m = only(&nodes, "a", "fill_under_hug");
    assert!(m.contains("turns into a hug track"), "{m}");
}

#[test]
fn a_fill_child_in_the_default_column_of_a_frame_that_hugs_is_reported_on_the_child_only() {
    let nodes = grid(json!({ "sw": "hug" }), &[("a", json!({ "sw": "fill" }))]);
    assert_eq!(hug_codes(&nodes), [pair("a", "fill_under_hug")]);
}

#[test]
fn a_fill_child_in_a_fixed_or_fill_track_of_a_frame_that_does_not_hug_is_not_reported() {
    // A stretch in a fixed track is the track; a stretch in a fill track of a fixed frame is its share.
    let nodes = grid(
        json!({
            "columns": [{ "kind": "fixed", "size": 50 }, { "kind": "fill" }],
            "rows": [{ "kind": "fixed", "size": 20 }, { "kind": "fill" }]
        }),
        &[
            ("a", json!({ "sw": "fill", "sh": "fill" })),
            ("b", json!({ "sw": "fill", "sh": "fill" })),
            ("c", json!({ "sw": "fill", "sh": "fill" })),
            ("d", json!({ "sw": "fill", "sh": "fill" })),
        ],
    );
    assert!(hug_codes(&nodes).is_empty());
}

#[test]
fn a_fill_child_in_a_fixed_track_of_a_frame_that_hugs_is_not_reported() {
    let nodes = grid(
        json!({ "sw": "hug", "columns": [{ "kind": "fixed", "size": 100 }] }),
        &[("a", json!({ "sw": "fill" }))],
    );
    assert!(hug_codes(&nodes).is_empty());
}

#[test]
fn a_fill_height_in_an_implicit_row_is_reported_for_the_height() {
    // No `rows`: the row of the child is hug.
    let nodes = grid(json!({}), &[("a", json!({ "sh": "fill" }))]);
    assert_eq!(hug_codes(&nodes), [pair("a", "fill_under_hug")]);
    let m = only(&nodes, "a", "fill_under_hug");
    assert!(m.contains("height") && m.contains("hug track"), "{m}");
}

#[test]
fn a_child_that_fills_both_axes_is_reported_once_for_each() {
    let nodes = grid(
        json!({ "columns": [{ "kind": "hug" }] }),
        &[("a", json!({ "sw": "fill", "sh": "fill" }))],
    );
    let n = findings(&nodes)
        .iter()
        .filter(|f| f.id == "a" && f.code == "fill_under_hug")
        .count();
    assert_eq!(n, 2);
}

#[test]
fn a_fill_child_whose_span_holds_a_hug_track_among_others_is_reported() {
    // Columns fixed and hug; `a` spans both.
    let nodes = grid(
        json!({ "columns": [{ "kind": "fixed", "size": 50 }, { "kind": "hug" }] }),
        &[("a", json!({ "sw": "fill", "cell": { "colSpan": 2 } }))],
    );
    assert_eq!(hug_codes(&nodes), [pair("a", "fill_under_hug")]);
}

#[test]
fn an_absolute_child_and_a_child_that_does_not_fill_are_not_reported() {
    let nodes = grid(
        json!({ "columns": [{ "kind": "hug" }] }),
        &[
            ("a", json!({ "absolute": true, "sw": "fill", "sh": "fill" })),
            ("b", json!({ "sw": "hug", "sh": "fixed" })),
        ],
    );
    assert!(hug_codes(&nodes).is_empty());
}

#[test]
fn a_child_over_two_hug_columns_is_reported_as_a_span_over_hug() {
    let nodes = grid(
        json!({ "columns": [{ "kind": "hug" }, { "kind": "hug" }] }),
        &[("a", json!({ "cell": { "colSpan": 2 } }))],
    );
    assert_eq!(hug_codes(&nodes), [pair("a", "span_over_hug")]);
    let m = only(&nodes, "a", "span_over_hug");
    assert!(m.contains("columns") && m.contains("hug"), "{m}");
}

#[test]
fn a_child_over_one_hug_column_is_the_case_the_contract_promises_and_is_not_reported() {
    let nodes = grid(
        json!({ "columns": [{ "kind": "hug" }, { "kind": "fixed", "size": 40 }] }),
        &[("a", json!({ "cell": { "colSpan": 2 } }))],
    );
    assert!(hug_codes(&nodes).is_empty());
}

#[test]
fn a_span_that_crosses_a_fill_track_asks_nothing_of_the_hug_tracks_and_is_not_reported() {
    let nodes = grid(
        json!({ "columns": [{ "kind": "hug" }, { "kind": "hug" }, { "kind": "fill" }] }),
        &[("a", json!({ "cell": { "colSpan": 3 } }))],
    );
    assert!(hug_codes(&nodes).is_empty());
}

#[test]
fn a_span_over_two_fill_columns_of_a_frame_that_hugs_is_a_span_over_hug() {
    let nodes = grid(
        json!({ "sw": "hug", "columns": [{ "kind": "fill" }, { "kind": "fill" }] }),
        &[("a", json!({ "cell": { "colSpan": 2 } }))],
    );
    assert_eq!(
        hug_codes(&nodes),
        [
            pair("a", "span_over_hug"),
            pair("g", "fill_track_under_hug")
        ]
    );
}

#[test]
fn a_row_span_over_two_implicit_rows_is_reported_for_the_rows() {
    let nodes = grid(
        json!({}),
        &[("a", json!({ "cell": { "col": 1, "row": 1, "rowSpan": 2 } }))],
    );
    assert_eq!(hug_codes(&nodes), [pair("a", "span_over_hug")]);
    assert!(only(&nodes, "a", "span_over_hug").contains("rows"));
}

#[test]
fn a_span_over_hug_in_both_directions_is_reported_for_each() {
    let nodes = grid(
        json!({ "columns": [{ "kind": "hug" }, { "kind": "hug" }] }),
        &[(
            "a",
            json!({ "cell": { "col": 1, "row": 1, "colSpan": 2, "rowSpan": 2 } }),
        )],
    );
    let n = findings(&nodes)
        .iter()
        .filter(|f| f.code == "span_over_hug")
        .count();
    assert_eq!(n, 2);
}

#[test]
fn the_rules_of_the_tracks_hold_when_a_hug_text_keeps_the_size_rules_away() {
    // A hug text among the children leaves a frame out of the size rules (`overflow`, `zero_fill`), because its size is the
    // caller's measurer's. These three findings read the tracks and the modes and no size, so they are still reported.
    let mut nodes = grid(
        json!({ "sw": "hug", "columns": [{ "kind": "fill" }, { "kind": "hug" }, { "kind": "hug" }] }),
        &[
            ("a", json!({ "sw": "fill" })),
            ("b", json!({ "cell": { "col": 2, "row": 2, "colSpan": 2 } })),
        ],
    );
    nodes.push(node(
        "t",
        "text",
        Some("g"),
        json!({ "pos": "z", "text": "hi", "fontSize": 10, "sw": "hug", "sh": "hug" }),
    ));
    assert_eq!(
        hug_codes(&nodes),
        [
            pair("a", "fill_under_hug"),
            pair("b", "span_over_hug"),
            pair("g", "fill_track_under_hug"),
        ]
    );
}

#[test]
fn a_cell_on_a_child_of_a_frame_that_is_not_a_grid_is_not_a_span_over_hug() {
    // The stale `cell` of a child of a column is kept on purpose and means nothing there.
    let nodes = [
        node(
            "c",
            "frame",
            None,
            json!({ "layout": "column", "w": 100, "h": 100, "padding": 0 }),
        ),
        node(
            "a",
            "rect",
            Some("c"),
            json!({ "w": 10, "h": 10, "cell": { "col": 1, "row": 1, "colSpan": 2, "rowSpan": 2 } }),
        ),
    ];
    assert!(hug_codes(&nodes).is_empty());
}
