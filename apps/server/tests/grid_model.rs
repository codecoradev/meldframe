//! E3.6 slice 1: an agent writes the grid fields (`columns`, `rows`, `cell`) through apply_commands and reads them back;
//! a malformed one, a 25th track and `layout: grid` itself (refused until the export can write it) are refused with their
//! codes. The tool text does not name them yet: that is slice 5 of `docs/grid-layout.md`.

#[path = "mcp_common/mod.rs"]
mod common;
use common::*;
use serde_json::json;

#[tokio::test]
async fn an_agent_sets_the_grid_fields_and_reads_them_back() {
    let h = start().await;
    let c = connect(&h, AGENT).await;
    let r = call(
        &c,
        "apply_commands",
        json!({"file": "f1", "idempotencyKey": "k1", "commands": [
            {"type": "addNode", "node": {"id": "g", "name": "Plan grid", "type": "frame",
                "columns": [{"kind": "fill"}, {"kind": "fixed", "size": 160}], "rows": [{"kind": "hug"}]}},
            {"type": "addNode", "node": {"id": "head", "name": "Head", "type": "rect", "parentId": "g",
                "cell": {"col": 1, "row": 1, "colSpan": 2}}}]}),
    )
    .await;
    assert!(!r.is_error, "{}", r.body);
    let n = call(&c, "get_nodes", json!({"file": "f1", "ids": ["g", "head"]})).await;
    assert_eq!(
        n.body["nodes"][0]["columns"],
        json!([{"kind": "fill"}, {"kind": "fixed", "size": 160.0}]),
        "{}",
        n.body
    );
    assert_eq!(n.body["nodes"][0]["rows"], json!([{"kind": "hug"}]));
    assert_eq!(
        n.body["nodes"][1]["cell"],
        json!({"col": 1, "row": 1, "colSpan": 2})
    );
    let r = call(
        &c,
        "apply_commands",
        json!({"file": "f1", "idempotencyKey": "k2", "commands": [
            {"type": "updateNode", "id": "g", "patch": {"columns": []}},
            {"type": "updateNode", "id": "head", "patch": {"cell": null}}]}),
    )
    .await;
    assert!(!r.is_error, "{}", r.body);
    let n = call(&c, "get_nodes", json!({"file": "f1", "ids": ["g", "head"]})).await;
    assert!(n.body["nodes"][0].get("columns").is_none(), "{}", n.body);
    assert!(n.body["nodes"][1].get("cell").is_none(), "{}", n.body);
}

#[tokio::test]
async fn a_malformed_track_is_refused_with_its_code_and_a_grid_passes() {
    let h = start().await;
    let c = connect(&h, AGENT).await;
    let many: Vec<_> = (0..25).map(|_| json!({"kind": "fill"})).collect();
    let cases = [
        (json!({"columns": [{"kind": "fixed"}]}), "E_INVALID_GRID"),
        (
            json!({"rows": [{"kind": "hug", "size": 4}]}),
            "E_INVALID_GRID",
        ),
        (json!({"columns": many}), "E_TOO_MANY_ENTRIES"),
        (
            json!({"columns": [{"kind": "fill", "size": 0.5}]}),
            "E_OUT_OF_RANGE",
        ),
    ];
    for (i, (fields, code)) in cases.into_iter().enumerate() {
        let mut node = json!({"id": format!("n{i}"), "name": "N", "type": "frame"});
        node.as_object_mut()
            .unwrap()
            .extend(fields.as_object().unwrap().clone());
        let r = call(
            &c,
            "apply_commands",
            json!({"file": "f1", "idempotencyKey": format!("k{i}"), "commands": [
                {"type": "addNode", "node": node}]}),
        )
        .await;
        assert!(r.is_error, "{fields}: {}", r.body);
        assert_eq!(r.body["error"]["code"], code, "{fields}: {}", r.body);
    }
    // `layout: grid` itself passes now: the core lays it out and the export writes it (E3.6 slice 3).
    let r = call(
        &c,
        "apply_commands",
        json!({"file": "f1", "idempotencyKey": "kg", "commands": [
            {"type": "addNode", "node": {"id": "gf", "name": "G", "type": "frame", "layout": "grid",
             "columns": [{"kind": "fixed", "size": 40}, {"kind": "fill"}]}}]}),
    )
    .await;
    assert!(!r.is_error, "{}", r.body);
    // The malformed cell of a child is still refused.
    let r = call(
        &c,
        "apply_commands",
        json!({"file": "f1", "idempotencyKey": "kc", "commands": [
            {"type": "addNode", "node": {"id": "a", "name": "A", "type": "rect", "parentId": "gf", "cell": {"col": 2}}}]}),
    )
    .await;
    assert!(r.is_error, "{}", r.body);
    assert_eq!(r.body["error"]["code"], "E_INVALID_GRID", "{}", r.body);
}

#[tokio::test]
async fn get_tree_names_the_grid_findings_and_get_nodes_carries_the_grid_fields() {
    let h = start().await;
    let c = connect(&h, AGENT).await;
    // A grid frame whose child names a cell past the last column: the finding `grid_cell_outside`.
    let r = call(
        &c,
        "apply_commands",
        json!({"file": "f1", "idempotencyKey": "kw", "commands": [
            {"type": "addNode", "node": {"id": "gf", "name": "Grid", "type": "frame", "layout": "grid",
             "w": 300, "h": 200,
             "columns": [{"kind": "fixed", "size": 80}, {"kind": "fill"}]}},
            {"type": "addNode", "node": {"id": "out", "name": "Outside", "type": "rect", "parentId": "gf",
             "w": 30, "h": 20, "cell": {"col": 5, "row": 1}}}]}),
    )
    .await;
    assert!(!r.is_error, "{}", r.body);
    let t = call(&c, "get_tree", json!({"file": "f1"})).await;
    assert!(!t.is_error, "{}", t.body);
    let warnings = format!("{:?}", t.body["warnings"]);
    assert!(
        warnings.contains("grid_cell_outside"),
        "get_tree names the grid findings: {warnings}"
    );
    // get_nodes carries the grid fields of both nodes.
    let n = call(&c, "get_nodes", json!({"file": "f1", "ids": ["gf", "out"]})).await;
    assert_eq!(n.body["nodes"][0]["layout"], json!("grid"), "{}", n.body);
    assert_eq!(
        n.body["nodes"][0]["columns"].as_array().map(|a| a.len()),
        Some(2)
    );
    assert_eq!(n.body["nodes"][1]["cell"]["col"], json!(5));
}
