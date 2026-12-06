//! The world of the tests of ADR-0022 slice 17: the whole server as the other seam tests build it, with the routes where a
//! person answers approvals merged in, an authenticator that knows people by their session cookie (two in one
//! workspace, one in another) and agents by their bearer token, and the page of the server at `APP`.
#![allow(dead_code, reason = "each test binary uses a part of these helpers")]

use crate::mcp_common::{Harness, call, config, connect, frame, text};
use crate::principal_world::{ALL, Wiring, world_with};
use meldframe_http::{
    AuthError, AuthFuture, Authenticator, Config, Credential, Identity, PublicOrigin,
};
use meldframe_principal::Principal;
use reqwest::{Method, RequestBuilder, header::HeaderMap};
use serde_json::{Value, json};
use std::sync::Arc;
use std::time::Duration;
use tokio::io::{AsyncReadExt, AsyncWriteExt};

pub const APP: &str = "https://app.example.com";
/// Bea and Dee are people of `ws_1`, Cy is a person of `ws_2`; the value is what the cookie carries.
pub const BEA: &str = "sid-bea-0123456789abcdef";
pub const DEE: &str = "sid-dee-0123456789abcdef";
pub const CY: &str = "sid-cy-0123456789abcdefgh";

/// A cookie is a person's session, and any bearer token is as `principal_world::Fixed` knows it.
pub struct Sessions;

impl Authenticator for Sessions {
    fn authenticate<'a>(&'a self, credential: Credential<'a>) -> AuthFuture<'a> {
        let answer = match (credential.as_cookie(), credential.as_bearer()) {
            (Some(BEA), _) => Ok(Principal::person("ws_1", "user:bea")),
            (Some(DEE), _) => Ok(Principal::person("ws_1", "user:dee")),
            (Some(CY), _) => Ok(Principal::person("ws_2", "user:cy")),
            (None, Some(token)) => crate::principal_world::who_of(token).ok_or(()),
            _ => Err(()),
        };
        let answer = answer
            .map(Identity::new)
            .map_err(|()| AuthError::Unauthenticated);
        Box::pin(std::future::ready(answer))
    }
}

/// The limits of `config()` with the page of the server named, so that a session cookie is a credential at all.
pub fn page_config() -> Config {
    Config {
        public_origin: Some(PublicOrigin::parse(APP).unwrap()),
        ..config()
    }
}

pub fn wiring(config: Config) -> Wiring {
    Wiring {
        auth: Some(Arc::new(Sessions)),
        config: Some(config),
        approvals: true,
        ..Wiring::default()
    }
}

/// The server with the routes, and a file `f` holding a frame `hero` with a text and a frame `side`, written by the agent
/// with every tier.
pub async fn start() -> Harness {
    started(wiring(page_config())).await
}

pub async fn started(wiring: Wiring) -> Harness {
    let h = world_with(wiring).await;
    let c = connect(&h, ALL.token).await;
    let seed = json!({"file": "f", "idempotencyKey": "seed", "commands": [
        frame("hero", "Hero"), text("title", "hero", "hi"), frame("side", "Side")]});
    let r = call(&c, "apply_commands", seed).await;
    assert!(!r.is_error, "{}", r.body);
    h
}

/// The agent asks to delete `node` of `f`: the id of the approval it was told to wait for.
pub async fn ask(h: &Harness, node: &str, key: &str) -> String {
    let v = agent_delete(h, node, key).await;
    assert_eq!(v["error"]["code"], "approval_required", "{v}");
    v["error"]["approvalId"].as_str().unwrap().to_owned()
}

/// What the agent's delete of `node` gets over REST, by bearer token.
pub async fn agent_delete(h: &Harness, node: &str, key: &str) -> Value {
    let ops = json!({"ops": [{"key": key, "command": {"type": "removeNode", "id": node}}]});
    let r = reqwest::Client::new()
        .post(format!("http://{}/v1/files/f/tools/apply_commands", h.addr))
        .bearer_auth(ALL.token)
        .json(&ops)
        .send()
        .await
        .unwrap();
    let status = r.status().as_u16();
    let mut v: Value = r.json().await.unwrap();
    v["status"] = json!(status);
    v
}

/// How many nodes the file has now.
pub fn nodes(h: &Harness) -> usize {
    let room = |r: &meldframe_host::Room<_>| r.nodes().len();
    h.spy
        .server
        .with_server(|s| s.with_room("ws_1", "f", room))
        .unwrap()
}

/// What an answer was.
pub struct Seen {
    pub status: u16,
    pub headers: HeaderMap,
    pub body: Value,
}

impl Seen {
    pub fn code(&self) -> &str {
        self.body["error"]["code"].as_str().unwrap_or("")
    }
}

pub fn request(h: &Harness, method: &str, path: &str) -> RequestBuilder {
    let method = Method::from_bytes(method.as_bytes()).unwrap();
    let client = reqwest::Client::builder()
        .timeout(Duration::from_secs(5))
        .build()
        .unwrap();
    client.request(method, format!("http://{}{path}", h.addr))
}

/// As the page of the server: the session cookie and the page's origin.
pub fn page(req: RequestBuilder, sid: &str) -> RequestBuilder {
    req.header("cookie", format!("__Host-mf_sid={sid}"))
        .header("origin", APP)
}

pub async fn seen(req: RequestBuilder) -> Seen {
    let r = req.send().await.unwrap();
    let (status, headers) = (r.status().as_u16(), r.headers().clone());
    let body = r.json().await.unwrap_or(Value::Null);
    Seen {
        status,
        headers,
        body,
    }
}

pub fn decision_path(id: &str) -> String {
    format!("/v1/approvals/{id}/decision")
}

/// The list the person with cookie `sid` is given.
pub async fn list(h: &Harness, sid: &str) -> Seen {
    seen(page(request(h, "GET", "/v1/approvals"), sid)).await
}

/// The person's answer: `approve` or `deny`.
pub async fn answer(h: &Harness, sid: &str, id: &str, word: &str) -> Seen {
    let body = json!({ "decision": word }).to_string();
    let req = request(h, "POST", &decision_path(id)).header("content-type", "application/json");
    seen(page(req, sid).body(body)).await
}

/// The ids in a list, in order.
pub fn ids(listed: &Seen) -> Vec<String> {
    let all = listed.body["approvals"].as_array().expect("a list");
    all.iter()
        .map(|a| a["id"].as_str().unwrap().to_owned())
        .collect()
}

// What the hostile tests share: a server with one approval waiting, and requests written by hand.

/// The server with one approval waiting, and its id.
pub async fn waiting() -> (Harness, String) {
    let h = start().await;
    let id = ask(&h, "hero", "del-1").await;
    (h, id)
}

/// The approval is still there, unanswered, and the person can still answer it.
pub async fn still_waits(h: &Harness, id: &str) {
    assert_eq!(ids(&list(h, BEA).await), [id], "the approval was touched");
    let said = answer(h, BEA, id, "approve").await;
    assert_eq!(said.status, 200, "{}", said.body);
}

/// What a hand-written request got: the status and the body.
pub struct Wire {
    pub status: u16,
    pub body: String,
}

impl Wire {
    pub fn code(&self) -> String {
        let v: serde_json::Value = serde_json::from_str(&self.body).unwrap_or_default();
        v["error"]["code"].as_str().unwrap_or("").to_owned()
    }
}

pub fn page_lines() -> Vec<String> {
    vec![
        format!("cookie: __Host-mf_sid={BEA}"),
        format!("origin: {APP}"),
    ]
}

/// Sends the bytes of a request as they are and reads the answer to the end of the connection.
pub async fn wire(h: &Harness, head: &str, body: &[u8], wait: Duration) -> Wire {
    let mut s = tokio::net::TcpStream::connect(h.addr).await.unwrap();
    s.write_all(head.as_bytes()).await.unwrap();
    s.write_all(body).await.unwrap();
    let mut got = Vec::new();
    let read = tokio::time::timeout(wait, s.read_to_end(&mut got)).await;
    assert!(read.is_ok(), "the server kept the connection open");
    let text = String::from_utf8_lossy(&got).into_owned();
    let (head, body) = text.split_once("\r\n\r\n").unwrap_or((&text, ""));
    let status = head
        .split(' ')
        .nth(1)
        .and_then(|s| s.parse().ok())
        .unwrap_or(0);
    Wire {
        status,
        body: body.to_owned(),
    }
}

/// A `POST` to `path` from the person's page with `extra` header lines, and the body with the length it has.
pub async fn post(h: &Harness, path: &str, extra: &[&str], body: &[u8]) -> Wire {
    let mut head = format!("POST {path} HTTP/1.1\r\nhost: x\r\nconnection: close\r\n");
    for line in page_lines()
        .iter()
        .map(String::as_str)
        .chain(extra.iter().copied())
    {
        head += &format!("{line}\r\n");
    }
    head += &format!("content-length: {}\r\n\r\n", body.len());
    wire(h, &head, body, Duration::from_secs(5)).await
}

pub const JSON: &str = "content-type: application/json";
pub const APPROVE: &[u8] = br#"{"decision":"approve"}"#;
