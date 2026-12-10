//! The MCP revision of 2026-07-28 on `/mcp`: Claude opens a connector with `server/discover` and the
//! `MCP-Protocol-Version` and `Mcp-Method` headers, then asks `tools/list` and `tools/call` with no session, each
//! request carrying its own `_meta`. The route is `rmcp` only (decision 14) and serves that through rmcp's own stateless
//! path; these tests ask the real route, over raw HTTP, so a change of the rmcp configuration that turns it off fails
//! here. The older handshake (`initialize` and a session) is run by every test that uses the rmcp client.

#[path = "mcp_common/mod.rs"]
mod common;
use common::*;
use serde_json::{Value, json};

const MODERN: &str = "2026-07-28";

fn meta() -> Value {
    json!({
        "io.modelcontextprotocol/protocolVersion": MODERN,
        "io.modelcontextprotocol/clientCapabilities": {},
        "io.modelcontextprotocol/clientInfo": {"name": "claude-ai", "version": "1"},
    })
}

/// One request of the modern revision: the version and method headers, the per-request `_meta`, no session.
async fn modern(h: &Harness, method: &str, name: Option<&str>, mut params: Value) -> (u16, Value) {
    params["_meta"] = meta();
    let mut request = reqwest::Client::new()
        .post(format!("http://{}/mcp", h.addr))
        .header("accept", "application/json, text/event-stream")
        .header("mcp-protocol-version", MODERN)
        .header("mcp-method", method)
        .bearer_auth(AGENT)
        .json(&json!({"jsonrpc": "2.0", "id": 1, "method": method, "params": params}));
    // `tools/call` names the tool in a header as well, which the route checks against the body.
    if let Some(name) = name {
        request = request.header("mcp-name", name);
    }
    answer(request.send().await.unwrap()).await
}

/// The status and the one JSON-RPC message of an answer, whether it came as JSON or as an event stream.
async fn answer(reply: reqwest::Response) -> (u16, Value) {
    let status = reply.status().as_u16();
    assert!(
        reply.headers().get("mcp-session-id").is_none(),
        "the modern revision has no session"
    );
    let text = reply.text().await.unwrap();
    let data = text
        .lines()
        .find_map(|l| l.strip_prefix("data:"))
        .map_or(text.as_str(), str::trim);
    let json = serde_json::from_str(data).unwrap_or_else(|e| panic!("{e}: {text}"));
    (status, json)
}

#[tokio::test]
async fn server_discover_names_the_modern_revision_and_the_tools_capability() {
    let h = start().await;
    let (status, body) = modern(&h, "server/discover", None, json!({})).await;
    assert_eq!(status, 200, "{body}");
    let result = &body["result"];
    let versions: Vec<&str> = result["supportedVersions"]
        .as_array()
        .unwrap_or_else(|| panic!("{body}"))
        .iter()
        .filter_map(Value::as_str)
        .collect();
    assert!(versions.contains(&MODERN), "{versions:?}");
    assert!(result["capabilities"]["tools"].is_object(), "{body}");
    assert_eq!(body["id"], 1);
}

#[tokio::test]
async fn tools_list_and_tools_call_are_served_with_no_session() {
    let h = start().await;
    let (status, body) = modern(&h, "tools/list", None, json!({})).await;
    assert_eq!(status, 200, "{body}");
    let names: Vec<&str> = body["result"]["tools"]
        .as_array()
        .unwrap_or_else(|| panic!("{body}"))
        .iter()
        .filter_map(|t| t["name"].as_str())
        .collect();
    for want in ["whoami", "apply_commands", "get_tree"] {
        assert!(names.contains(&want), "{want} in {names:?}");
    }
    let (status, body) = modern(
        &h,
        "tools/call",
        Some("whoami"),
        json!({"name": "whoami", "arguments": {}}),
    )
    .await;
    assert_eq!(status, 200, "{body}");
    assert_eq!(body["result"]["isError"], json!(false), "{body}");
}

#[tokio::test]
async fn a_modern_request_still_needs_a_credential_and_the_headers_must_agree_with_the_meta() {
    let h = start().await;
    let post = |token: Option<&str>, version: &str| {
        let mut req = reqwest::Client::new()
            .post(format!("http://{}/mcp", h.addr))
            .header("accept", "application/json, text/event-stream")
            .header("mcp-protocol-version", version)
            .header("mcp-method", "tools/list")
            .json(&json!({"jsonrpc": "2.0", "id": 1, "method": "tools/list", "params": {"_meta": meta()}}));
        if let Some(token) = token {
            req = req.bearer_auth(token);
        }
        req.send()
    };
    // No credential: the gate answers before MCP does, as for the older revision.
    assert_eq!(post(None, MODERN).await.unwrap().status().as_u16(), 401);
    assert_eq!(
        post(Some("not-a-token-at-all-0000"), MODERN)
            .await
            .unwrap()
            .status()
            .as_u16(),
        401
    );
    // A header that says another version than the `_meta` is a mismatch, answered 400.
    let (status, body) = answer(post(Some(AGENT), "2025-06-18").await.unwrap()).await;
    assert_eq!(status, 400, "{body}");
    assert_eq!(body["error"]["code"], json!(-32020), "{body}");
}
