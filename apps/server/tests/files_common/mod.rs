//! The helpers of the file list tests that go over REST: the world with the file routes, a request that keeps the headers, and
//! the calls the tests make most.
#![allow(dead_code, reason = "each test binary uses a part of these helpers")]

use crate::mcp_common::*;
use crate::principal_world::*;
use serde_json::{Value, json};

pub async fn files_world() -> Harness {
    world_with(Wiring {
        files: true,
        ..Wiring::default()
    })
    .await
}

/// The status, the `Cache-Control` header and the JSON body of a request as `who`.
pub async fn ask(
    h: &Harness,
    who: &Who,
    method: &str,
    path: &str,
    body: Option<Value>,
) -> (u16, Option<String>, Value) {
    let method = reqwest::Method::from_bytes(method.as_bytes()).unwrap();
    let mut req = reqwest::Client::new()
        .request(method, format!("http://{}{path}", h.addr))
        .bearer_auth(who.token);
    if let Some(b) = body {
        req = req
            .header("content-type", "application/json")
            .body(b.to_string());
    }
    let r = req.send().await.unwrap();
    let status = r.status().as_u16();
    let cache = r
        .headers()
        .get("cache-control")
        .map(|v| v.to_str().unwrap().to_owned());
    (status, cache, r.json().await.unwrap_or(Value::Null))
}

pub async fn get(h: &Harness, who: &Who, path: &str) -> (u16, Value) {
    let (s, _, v) = ask(h, who, "GET", path, None).await;
    (s, v)
}

pub async fn make(h: &Harness, who: &Who, file: &str, title: Option<&str>) -> (u16, Value) {
    let mut body = json!({"file": file});
    if let Some(t) = title {
        body["title"] = json!(t);
    }
    let (s, _, v) = ask(h, who, "POST", "/v1/files", Some(body)).await;
    (s, v)
}

pub fn ids(v: &Value) -> Vec<String> {
    v["files"]
        .as_array()
        .expect("a files array")
        .iter()
        .map(|f| f["id"].as_str().unwrap().to_owned())
        .collect()
}

/// A write of one op by REST, which makes the file as its first op does.
pub async fn write(h: &Harness, who: &Who, file: &str, key: &str) {
    let body = json!({"ops": [{"key": key, "command": {"type": "addNode",
        "node": {"id": "n", "type": "frame", "name": "N", "w": 10, "h": 10}}}]});
    let (s, v) = rest(
        h,
        who,
        "POST",
        &format!("/v1/files/{file}/tools/apply_commands"),
        Some(body),
    )
    .await;
    assert_eq!(s, 200, "{v}");
}
