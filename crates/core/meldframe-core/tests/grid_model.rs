//! E3.6 slice 1: the model of a grid through the core's submit-a-command seam (`docs/grid-layout.md` sections 4 and
//! 11.2). A frame holds `columns` and `rows` as lists of tracks and a child holds a `cell`; each is additive, validated,
//! undoable, and a file from before them loads unchanged. `layout: grid` itself is refused until the export lays it out
//! (the guard of slice 1, removed by slice 3).

// Under WASM the same tests run through wasm-bindgen-test (`just wasm-test`).
#[cfg(target_arch = "wasm32")]
use wasm_bindgen_test::wasm_bindgen_test as test;

use meldframe_core::{Limits, apply_command};
use meldframe_protocol::{Cell, Command, Node, Track, TrackKind};
use serde_json::{Value, json};

fn apply(nodes: &mut Vec<Node>, v: Value) -> Result<(), meldframe_core::ApplyError> {
    apply_command(
        nodes,
        &serde_json::from_value::<Command>(v).unwrap(),
        &Limits::default(),
    )
}

fn wire(nodes: &[Node], id: &str) -> Value {
    serde_json::to_value(nodes.iter().find(|n| n.id == id).unwrap()).unwrap()
}

fn update(id: &str, patch: Value) -> Value {
    json!({"type": "updateNode", "id": id, "patch": patch})
}

/// A frame `g` with a rect `c` in it.
fn doc() -> Vec<Node> {
    let mut ns = vec![];
    apply(
        &mut ns,
        json!({"type": "addNode", "node": {"id": "g", "type": "frame"}}),
    )
    .unwrap();
    apply(
        &mut ns,
        json!({"type": "addNode", "node": {"id": "c", "type": "rect", "parentId": "g"}}),
    )
    .unwrap();
    ns
}

fn node<'a>(ns: &'a [Node], id: &str) -> &'a Node {
    ns.iter().find(|n| n.id == id).unwrap()
}

fn tracks(n: usize) -> Value {
    Value::Array((0..n).map(|_| json!({"kind": "fill"})).collect())
}

#[test]
fn a_frame_takes_columns_and_rows_in_an_update_and_reads_them_back() {
    let mut ns = doc();
    apply(
        &mut ns,
        update(
            "g",
            json!({"columns": [{"kind": "fixed", "size": 120}, {"kind": "fill"}], "rows": [{"kind": "hug"}]}),
        ),
    )
    .unwrap();
    let g = node(&ns, "g");
    assert_eq!(
        g.columns,
        vec![
            Track {
                kind: TrackKind::Fixed,
                size: Some(120.0)
            },
            Track {
                kind: TrackKind::Fill,
                size: None
            },
        ]
    );
    assert_eq!(
        g.rows,
        vec![Track {
            kind: TrackKind::Hug,
            size: None
        }]
    );
    let w = wire(&ns, "g");
    assert_eq!(
        w["columns"],
        json!([{"kind": "fixed", "size": 120.0}, {"kind": "fill"}])
    );
    assert_eq!(w["rows"], json!([{"kind": "hug"}]));
}

#[test]
fn an_update_replaces_the_whole_list_and_a_patch_that_leaves_it_out_keeps_it() {
    let mut ns = doc();
    apply(
        &mut ns,
        update("g", json!({"columns": [{"kind": "fill"}, {"kind": "hug"}]})),
    )
    .unwrap();
    apply(&mut ns, update("g", json!({"x": 5}))).unwrap();
    assert_eq!(node(&ns, "g").columns.len(), 2);
    apply(&mut ns, update("g", json!({"columns": [{"kind": "hug"}]}))).unwrap();
    assert_eq!(
        node(&ns, "g").columns,
        vec![Track {
            kind: TrackKind::Hug,
            size: None
        }]
    );
    apply(&mut ns, update("g", json!({"columns": []}))).unwrap();
    assert!(node(&ns, "g").columns.is_empty());
    assert!(wire(&ns, "g").get("columns").is_none());
}

#[test]
fn a_node_from_before_the_fields_loads_with_empty_lists_and_writes_none() {
    let n: Node = serde_json::from_str(r##"{"id":"old","type":"frame"}"##).unwrap();
    assert!(n.columns.is_empty() && n.rows.is_empty() && n.cell.is_none());
    let w = serde_json::to_value(&n).unwrap();
    for key in ["columns", "rows", "cell"] {
        assert!(
            w.get(key).is_none(),
            "`{key}` is written for a node without it"
        );
    }
}

#[test]
fn a_fill_track_may_carry_a_share_and_a_fixed_one_may_be_zero() {
    let mut ns = doc();
    apply(
        &mut ns,
        update(
            "g",
            json!({"columns": [{"kind": "fill", "size": 2.5}, {"kind": "fixed", "size": 0}, {"kind": "fill", "size": 100}]}),
        ),
    )
    .unwrap();
}

#[test]
fn a_cell_is_set_replaced_and_removed_and_the_spans_default_to_one() {
    let mut ns = doc();
    assert!(node(&ns, "c").cell.is_none());
    apply(
        &mut ns,
        update("c", json!({"cell": {"col": 2, "row": 3, "colSpan": 2}})),
    )
    .unwrap();
    assert_eq!(
        node(&ns, "c").cell,
        Some(Cell {
            col: Some(2),
            row: Some(3),
            col_span: 2,
            row_span: 1
        })
    );
    // Spans of 1 are not written, so the stored form is the short one.
    assert_eq!(
        wire(&ns, "c")["cell"],
        json!({"col": 2, "row": 3, "colSpan": 2})
    );
    // An auto-placed child may still span.
    apply(&mut ns, update("c", json!({"cell": {"rowSpan": 3}}))).unwrap();
    assert_eq!(wire(&ns, "c")["cell"], json!({"rowSpan": 3}));
    // A patch that leaves `cell` out keeps it.
    apply(&mut ns, update("c", json!({"x": 1}))).unwrap();
    assert!(node(&ns, "c").cell.is_some());
    apply(&mut ns, update("c", json!({"cell": null}))).unwrap();
    assert!(node(&ns, "c").cell.is_none());
    assert!(wire(&ns, "c").get("cell").is_none());
}

#[test]
fn a_cell_on_a_child_of_a_frame_that_is_not_a_grid_is_kept() {
    let mut ns = doc();
    apply(&mut ns, update("g", json!({"layout": "row"}))).unwrap();
    apply(&mut ns, update("c", json!({"cell": {"col": 1, "row": 1}}))).unwrap();
    assert!(node(&ns, "c").cell.is_some());
}

#[test]
fn a_twenty_fifth_track_is_refused_on_each_axis_and_twenty_four_are_taken() {
    let mut ns = doc();
    apply(
        &mut ns,
        update("g", json!({"columns": tracks(24), "rows": tracks(24)})),
    )
    .unwrap();
    let before = serde_json::to_string(&ns).unwrap();
    for field in ["columns", "rows"] {
        let e = apply(&mut ns, update("g", json!({ field: tracks(25) }))).unwrap_err();
        assert_eq!(e.code(), "E_TOO_MANY_ENTRIES", "{field}: {e}");
        assert!(e.to_string().contains(field), "{e}");
        let e = apply(
            &mut ns,
            json!({"type": "addNode", "node": {"id": "n", "type": "frame", field: tracks(25)}}),
        )
        .unwrap_err();
        assert_eq!(e.code(), "E_TOO_MANY_ENTRIES", "{field}: {e}");
    }
    assert_eq!(serde_json::to_string(&ns).unwrap(), before);
}

#[test]
fn a_malformed_track_or_cell_is_refused_invalid_grid_and_changes_nothing() {
    let mut ns = doc();
    let before = serde_json::to_string(&ns).unwrap();
    let cases = [
        (
            json!({"columns": [{"kind": "fixed"}]}),
            "fixed track needs a size",
        ),
        (
            json!({"rows": [{"kind": "hug", "size": 10}]}),
            "hug track takes no size",
        ),
        (
            json!({"columns": [{"kind": "fill"}, {"kind": "hug", "size": 0}]}),
            "hug track takes no size",
        ),
    ];
    for (patch, why) in cases {
        let e = apply(&mut ns, update("g", patch.clone())).unwrap_err();
        assert_eq!(e.code(), "E_INVALID_GRID", "{patch}: {e}");
        assert!(e.to_string().contains(why), "{e}");
    }
    for cell in [json!({"col": 2}), json!({"row": 1, "colSpan": 2})] {
        let e = apply(&mut ns, update("c", json!({ "cell": cell.clone() }))).unwrap_err();
        assert_eq!(e.code(), "E_INVALID_GRID", "{cell}: {e}");
        assert!(e.to_string().contains("col and row"), "{e}");
        let e = apply(
            &mut ns,
            json!({"type": "addNode", "node": {"id": "n", "type": "rect", "cell": cell}}),
        )
        .unwrap_err();
        assert_eq!(e.code(), "E_INVALID_GRID", "{e}");
    }
    assert_eq!(serde_json::to_string(&ns).unwrap(), before);
}

#[test]
fn a_number_outside_its_range_is_out_of_range_and_names_the_field() {
    let mut ns = doc();
    let before = serde_json::to_string(&ns).unwrap();
    let cases = [
        (
            "g",
            json!({"columns": [{"kind": "fill", "size": 0.5}]}),
            "columns.size",
        ),
        (
            "g",
            json!({"rows": [{"kind": "fill", "size": 101}]}),
            "rows.size",
        ),
        (
            "g",
            json!({"columns": [{"kind": "fixed", "size": -1}]}),
            "columns.size",
        ),
        (
            "g",
            json!({"rows": [{"kind": "fixed", "size": 100001}]}),
            "rows.size",
        ),
        ("c", json!({"cell": {"col": 0, "row": 1}}), "cell.col"),
        ("c", json!({"cell": {"col": 257, "row": 1}}), "cell.col"),
        ("c", json!({"cell": {"col": 1, "row": 0}}), "cell.row"),
        ("c", json!({"cell": {"col": 1, "row": 257}}), "cell.row"),
        ("c", json!({"cell": {"colSpan": 0}}), "cell.colSpan"),
        ("c", json!({"cell": {"colSpan": 257}}), "cell.colSpan"),
        ("c", json!({"cell": {"rowSpan": 0}}), "cell.rowSpan"),
        ("c", json!({"cell": {"rowSpan": 257}}), "cell.rowSpan"),
    ];
    for (id, patch, field) in cases {
        let e = apply(&mut ns, update(id, patch.clone())).unwrap_err();
        assert_eq!(e.code(), "E_OUT_OF_RANGE", "{patch}: {e}");
        assert!(e.to_string().contains(field), "{patch}: {e}");
    }
    assert_eq!(serde_json::to_string(&ns).unwrap(), before);
}

#[test]
fn the_edges_of_every_range_are_taken() {
    let mut ns = doc();
    apply(
        &mut ns,
        update(
            "g",
            json!({"columns": [{"kind": "fill", "size": 1}, {"kind": "fill", "size": 100}, {"kind": "fixed", "size": 100000}]}),
        ),
    )
    .unwrap();
    for cell in [
        json!({"col": 1, "row": 1}),
        json!({"col": 256, "row": 256, "colSpan": 256, "rowSpan": 256}),
    ] {
        apply(&mut ns, update("c", json!({ "cell": cell }))).unwrap();
    }
}

#[test]
fn an_unknown_member_of_a_track_or_a_cell_is_refused_not_ignored() {
    for bad in [
        json!({"type": "updateNode", "id": "g", "patch": {"columns": [{"kind": "fill", "weight": 2}]}}),
        json!({"type": "updateNode", "id": "g", "patch": {"columns": [{"kind": "auto"}]}}),
        json!({"type": "updateNode", "id": "c", "patch": {"cell": {"column": 1}}}),
    ] {
        assert!(
            serde_json::from_value::<Command>(bad.clone()).is_err(),
            "{bad}"
        );
    }
}

#[test]
fn layout_grid_is_refused_by_the_guard_until_the_export_can_write_it() {
    let mut ns = doc();
    let before = serde_json::to_string(&ns).unwrap();
    let e = apply(&mut ns, update("g", json!({"layout": "grid"}))).unwrap_err();
    assert_eq!(e.code(), "E_INVALID_GRID");
    assert!(e.to_string().contains("not available yet"), "{e}");
    let e = apply(
        &mut ns,
        json!({"type": "addNode", "node": {"id": "n", "type": "frame", "layout": "grid"}}),
    )
    .unwrap_err();
    assert_eq!(e.code(), "E_INVALID_GRID");
    assert_eq!(serde_json::to_string(&ns).unwrap(), before);
    // The other layouts are untouched by the guard.
    for layout in ["none", "row", "column"] {
        apply(&mut ns, update("g", json!({ "layout": layout }))).unwrap();
    }
}
