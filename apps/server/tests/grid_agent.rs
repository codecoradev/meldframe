//! E3.6 slice 5, the agent surface of a grid (`docs/grid-layout.md` section 10): an agent builds a grid with
//! `apply_commands`, reads it back with `get_nodes`, sees the grid findings in `get_tree`, replaces its tracks with
//! `updateNode`, takes a cell away with `null`, meets each refusal code and hands the frame to code with `export_frame`;
//! and the tool text teaches it, so an agent does not have to guess the fields. A real MCP client, the real server.

#[path = "mcp_common/mod.rs"]
mod common;
use common::*;
use meldframe_http::mcp::McpConfig;
use meldframe_http::{DevTokens, Shared};
use meldframe_server::{Server, SharedServer};
use serde_json::{Value, json};
use std::net::SocketAddr;
use std::sync::Arc;
use std::sync::atomic::AtomicUsize;

/// The server of `common::start`, with the export tool among the extras, as the binary composes it.
async fn start() -> Harness {
    let server = Server::assemble();
    let policy = server.registry().policy_for(export::TOOL);
    let spy = Arc::new(Spy {
        server: Arc::new(SharedServer::new(server)),
        submits: AtomicUsize::new(0),
        atomic_submits: AtomicUsize::new(0),
        reads: AtomicUsize::new(0),
    });
    let tokens = DevTokens::parse(&format!(
        "{AGENT}:ws_1:agent:alpha,{PERSON}:ws_1:user:bea,{OTHER}:ws_2:agent:gamma"
    ))
    .unwrap();
    let shared: Arc<Shared> = meldframe_http::shared(Arc::new(tokens), spy.clone(), config());
    let tool = meldframe_http::export::tool(
        shared.clone(),
        spy.server.clone(),
        meldframe_http::check_of(meldframe_module::RiskTier::Read, policy),
    );
    let mcp = McpConfig {
        extra: vec![tool],
        ..Default::default()
    };
    let app = meldframe_http::routes(shared.clone()).merge(meldframe_http::mcp::routes(
        shared,
        spy.clone(),
        mcp,
    ));
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let addr = listener.local_addr().unwrap();
    tokio::spawn(async move {
        axum::serve(
            listener,
            app.into_make_service_with_connect_info::<SocketAddr>(),
        )
        .await
        .unwrap();
    });
    Harness { addr, spy }
}

/// The card grid of `docs/grid-layout.md` section 4.1 and of the skill: a header tile across three columns and a card.
fn card_grid() -> Vec<Value> {
    vec![
        json!({"type": "addNode", "node": {"id": "g", "type": "frame", "name": "Plan grid", "layout": "grid",
            "w": 600, "sh": "hug", "padding": 16, "gap": 12,
            "columns": [{"kind": "fill"}, {"kind": "fill"}, {"kind": "fixed", "size": 160}],
            "rows": [{"kind": "fixed", "size": 64}]}}),
        json!({"type": "addNode", "node": {"id": "head", "type": "rect", "name": "Header tile", "parentId": "g",
            "sw": "fill", "sh": "fill", "cell": {"col": 1, "row": 1, "colSpan": 3}}}),
        json!({"type": "addNode", "node": {"id": "a", "type": "frame", "name": "Starter card", "parentId": "g",
            "sw": "fill", "h": 120}}),
    ]
}

async fn apply(c: &Client, key: &str, commands: Vec<Value>) -> Called {
    call(
        c,
        "apply_commands",
        json!({"file": "f1", "idempotencyKey": key, "commands": commands}),
    )
    .await
}

/// The `(code, nodeId)` pairs of the warnings of `get_tree` whose code a grid can raise or share.
async fn findings(c: &Client) -> Vec<(String, String)> {
    let t = call(c, "get_tree", json!({"file": "f1"})).await;
    t.body["warnings"]
        .as_array()
        .unwrap()
        .iter()
        .map(|w| {
            (
                w["code"].as_str().unwrap().to_string(),
                w["nodeId"].as_str().unwrap().to_string(),
            )
        })
        .collect()
}

#[tokio::test]
async fn the_tool_text_teaches_the_layout_and_the_grid() {
    let h = start().await;
    let c = connect(&h, AGENT).await;
    let tools = c.list_all_tools().await.expect("tools");
    let apply = tools.iter().find(|t| t.name == "apply_commands").unwrap();
    let schema = serde_json::to_string(&apply.input_schema).unwrap();
    for word in [
        "layout (none, row, column or grid)",
        "gap",
        "sw and sh",
        "justify",
        "columns",
        "rows",
        "fixed with a size",
        "fill with an optional share",
        "hug",
        "up to 24",
        "one fill column",
        "colSpan",
        "rowSpan",
        "next free cell",
        "treated as fixed",
        "replaces the whole columns or rows list",
        "cell null removes",
    ] {
        assert!(schema.contains(word), "the schema lacks `{word}`: {schema}");
    }
    let tree = tools.iter().find(|t| t.name == "get_tree").unwrap();
    let d = tree.description.clone().unwrap_or_default();
    for code in [
        "grid_cell_outside",
        "fill_track_under_hug",
        "span_over_hug",
        "fill_under_hug",
        "zero_fill",
        "overflow",
        "smaller_than_padding",
    ] {
        assert!(d.contains(code), "the get_tree text lacks `{code}`: {d}");
    }
}

#[tokio::test]
async fn an_agent_builds_the_card_grid_reads_it_back_and_exports_it() {
    let h = start().await;
    let c = connect(&h, AGENT).await;
    let r = apply(&c, "k1", card_grid()).await;
    assert!(!r.is_error, "{}", r.body);
    let n = call(
        &c,
        "get_nodes",
        json!({"file": "f1", "ids": ["g", "head", "a"]}),
    )
    .await;
    let g = &n.body["nodes"][0];
    assert_eq!(g["layout"], "grid", "{}", n.body);
    assert_eq!(
        g["columns"],
        json!([{"kind": "fill"}, {"kind": "fill"}, {"kind": "fixed", "size": 160.0}]),
        "{}",
        n.body
    );
    assert_eq!(g["rows"], json!([{"kind": "fixed", "size": 64.0}]));
    assert_eq!(
        n.body["nodes"][1]["cell"],
        json!({"col": 1, "row": 1, "colSpan": 3})
    );
    assert!(n.body["nodes"][2].get("cell").is_none(), "{}", n.body);
    let grid_codes = ["grid_cell_outside", "fill_track_under_hug", "span_over_hug"];
    let got = findings(&c).await;
    assert!(
        got.iter()
            .all(|(code, _)| !grid_codes.contains(&code.as_str())),
        "a tidy grid has no grid finding: {got:?}"
    );
    let e = call(&c, "export_frame", json!({"file": "f1", "frame": "g"})).await;
    assert!(!e.is_error, "{}", e.body);
    let css = e.body["css"].as_str().unwrap();
    assert!(css.contains("display:grid"), "{css}");
    assert!(
        css.contains("grid-template-columns:minmax(0,1fr) minmax(0,1fr) 160px"),
        "{css}"
    );
    assert!(css.contains("grid-template-rows:64px"), "{css}");
    assert!(css.contains("grid-column:1 / span 3"), "{css}");
    let tw = call(
        &c,
        "export_frame",
        json!({"file": "f1", "frame": "g", "format": "tailwind"}),
    )
    .await;
    assert!(!tw.is_error, "{}", tw.body);
    let html = tw.body["html"].as_str().unwrap();
    assert!(html.contains("grid"), "{html}");
}

#[tokio::test]
async fn get_tree_names_what_a_grid_gets_wrong() {
    let h = start().await;
    let c = connect(&h, AGENT).await;
    let r = apply(
        &c,
        "k1",
        vec![
            // A cell past the last column.
            json!({"type": "addNode", "node": {"id": "cg", "type": "frame", "name": "Cell grid", "layout": "grid",
                "w": 400, "h": 200, "padding": 0, "columns": [{"kind": "fill"}, {"kind": "fill"}]}}),
            json!({"type": "addNode", "node": {"id": "late", "type": "rect", "name": "Late tile", "parentId": "cg",
                "w": 50, "h": 50, "cell": {"col": 2, "row": 1, "colSpan": 2}}}),
            // A fill track in a frame that hugs its width.
            json!({"type": "addNode", "node": {"id": "hg", "type": "frame", "name": "Hug grid", "layout": "grid",
                "x": 500, "sw": "hug", "h": 100, "columns": [{"kind": "fill"}, {"kind": "fixed", "size": 50}]}}),
            // A child over two hug tracks, and fill children in a hug column and in a hug row.
            json!({"type": "addNode", "node": {"id": "sp", "type": "frame", "name": "Span grid", "layout": "grid",
                "x": 1000, "w": 400, "h": 200, "padding": 0, "columns": [{"kind": "hug"}, {"kind": "hug"}]}}),
            json!({"type": "addNode", "node": {"id": "banner", "type": "rect", "name": "Banner", "parentId": "sp",
                "w": 300, "h": 20, "cell": {"col": 1, "row": 1, "colSpan": 2}}}),
            json!({"type": "addNode", "node": {"id": "stretch", "type": "rect", "name": "Stretch tile", "parentId": "sp",
                "sw": "fill", "w": 40, "h": 20, "cell": {"col": 1, "row": 2}}}),
            // Fixed tracks wider than the frame.
            json!({"type": "addNode", "node": {"id": "wt", "type": "frame", "name": "Wide tracks", "layout": "grid",
                "x": 1500, "w": 100, "h": 100, "padding": 0, "columns": [{"kind": "fixed", "size": 80}, {"kind": "fixed", "size": 80}]}}),
            json!({"type": "addNode", "node": {"id": "tile", "type": "rect", "name": "Tile", "parentId": "wt", "w": 10, "h": 10}}),
        ],
    )
    .await;
    assert!(!r.is_error, "{}", r.body);
    let got = findings(&c).await;
    for want in [
        ("grid_cell_outside", "late"),
        ("fill_track_under_hug", "hg"),
        ("span_over_hug", "banner"),
        ("fill_under_hug", "stretch"),
        ("overflow", "wt"),
    ] {
        assert!(
            got.contains(&(want.0.to_string(), want.1.to_string())),
            "{want:?} missing from {got:?}"
        );
    }
    assert!(
        !got.iter().any(|(_, id)| id == "cg" || id == "g"),
        "the cell is the only thing wrong with Cell grid: {got:?}"
    );
}

#[tokio::test]
async fn update_node_replaces_the_whole_track_list_and_null_takes_a_cell_away() {
    let h = start().await;
    let c = connect(&h, AGENT).await;
    assert!(!apply(&c, "k1", card_grid()).await.is_error);
    let r = apply(
        &c,
        "k2",
        vec![
            json!({"type": "updateNode", "id": "g", "patch": {"columns": [{"kind": "hug"}, {"kind": "fill", "size": 2}]}}),
            json!({"type": "updateNode", "id": "head", "patch": {"cell": null}}),
        ],
    )
    .await;
    assert!(!r.is_error, "{}", r.body);
    let n = call(&c, "get_nodes", json!({"file": "f1", "ids": ["g", "head"]})).await;
    assert_eq!(
        n.body["nodes"][0]["columns"],
        json!([{"kind": "hug"}, {"kind": "fill", "size": 2.0}]),
        "the three columns became these two: {}",
        n.body
    );
    assert_eq!(
        n.body["nodes"][0]["rows"],
        json!([{"kind": "fixed", "size": 64.0}]),
        "rows were not in the patch"
    );
    assert!(n.body["nodes"][1].get("cell").is_none(), "{}", n.body);
    // An empty list takes the explicit columns away: one fill column again.
    assert!(
        !apply(
            &c,
            "k3",
            vec![json!({"type": "updateNode", "id": "g", "patch": {"columns": []}})]
        )
        .await
        .is_error
    );
    let n = call(&c, "get_nodes", json!({"file": "f1", "ids": ["g"]})).await;
    assert!(n.body["nodes"][0].get("columns").is_none(), "{}", n.body);
}

/// The code of the refusal of one command, which must name it by index (the command before it is fine).
async fn refused(c: &Client, key: &str, command: Value) -> String {
    let r = apply(
        c,
        key,
        vec![
            json!({"type": "addNode", "node": {"id": format!("ok-{key}"), "type": "frame", "name": "Fine frame"}}),
            command,
        ],
    )
    .await;
    assert!(r.is_error, "{}", r.body);
    assert_eq!(r.body["error"]["index"], 1, "{}", r.body);
    let n = call(
        c,
        "get_nodes",
        json!({"file": "f1", "ids": [format!("ok-{key}")]}),
    )
    .await;
    assert_eq!(
        n.body["missing"],
        json!([format!("ok-{key}")]),
        "atomic: {}",
        n.body
    );
    let code = r.body["error"]["code"].as_str().unwrap().to_string();
    if code == "E_INVALID_GRID" {
        // The words `docs/error-codes.md` quotes.
        let words = r.body["error"]["message"].as_str().unwrap();
        assert!(words.contains("invalid grid: a "), "{words}");
    }
    code
}

#[tokio::test]
async fn each_grid_refusal_is_the_code_an_agent_sees() {
    let h = start().await;
    let c = connect(&h, AGENT).await;
    assert!(!apply(&c, "seed", card_grid()).await.is_error);
    let many: Vec<_> = (0..25).map(|_| json!({"kind": "hug"})).collect();
    let frame_cases = [
        (json!({"columns": [{"kind": "fixed"}]}), "E_INVALID_GRID"),
        (
            json!({"rows": [{"kind": "hug", "size": 4}]}),
            "E_INVALID_GRID",
        ),
        (json!({"columns": many.clone()}), "E_TOO_MANY_ENTRIES"),
        (json!({"rows": many}), "E_TOO_MANY_ENTRIES"),
        (
            json!({"columns": [{"kind": "fill", "size": 0.5}]}),
            "E_OUT_OF_RANGE",
        ),
        (
            json!({"columns": [{"kind": "fill", "size": 101}]}),
            "E_OUT_OF_RANGE",
        ),
        (
            json!({"rows": [{"kind": "fixed", "size": -1}]}),
            "E_OUT_OF_RANGE",
        ),
    ];
    let cell_cases = [
        (json!({"cell": {"col": 2}}), "E_INVALID_GRID"),
        (json!({"cell": {"row": 2}}), "E_INVALID_GRID"),
        (json!({"cell": {"col": 0, "row": 1}}), "E_OUT_OF_RANGE"),
        (json!({"cell": {"col": 1, "row": 257}}), "E_OUT_OF_RANGE"),
        (json!({"cell": {"colSpan": 0}}), "E_OUT_OF_RANGE"),
        (json!({"cell": {"rowSpan": 257}}), "E_OUT_OF_RANGE"),
    ];
    let mut n = 0;
    for (fields, code) in frame_cases {
        n += 1;
        let mut node =
            json!({"id": format!("n{n}"), "type": "frame", "name": "Grid frame", "layout": "grid"});
        node.as_object_mut()
            .unwrap()
            .extend(fields.as_object().unwrap().clone());
        let add = json!({"type": "addNode", "node": node});
        assert_eq!(refused(&c, &format!("a{n}"), add).await, code, "{fields}");
        let update = json!({"type": "updateNode", "id": "g", "patch": fields});
        assert_eq!(
            refused(&c, &format!("u{n}"), update).await,
            code,
            "{fields}"
        );
    }
    for (fields, code) in cell_cases {
        n += 1;
        let mut node =
            json!({"id": format!("n{n}"), "type": "rect", "name": "Grid tile", "parentId": "g"});
        node.as_object_mut()
            .unwrap()
            .extend(fields.as_object().unwrap().clone());
        let add = json!({"type": "addNode", "node": node});
        assert_eq!(refused(&c, &format!("a{n}"), add).await, code, "{fields}");
        let update = json!({"type": "updateNode", "id": "a", "patch": fields});
        assert_eq!(
            refused(&c, &format!("u{n}"), update).await,
            code,
            "{fields}"
        );
    }
    // The grid survived all of it as it was.
    let g = call(&c, "get_nodes", json!({"file": "f1", "ids": ["g"]})).await;
    assert_eq!(
        g.body["nodes"][0]["columns"].as_array().unwrap().len(),
        3,
        "{}",
        g.body
    );
}
