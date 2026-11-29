//! The server and the calls the client kind tests share (E8.1.8): one real server behind a real listener with the REST,
//! `/v1/ws`, live, snapshot and MCP routes over one shared state, and a call of each kind of transport that answers
//! with what the caller saw. Three credentials: an agent (no kind listed), a web one and a desktop one.
#![allow(dead_code)]

use futures_util::{SinkExt, StreamExt};
use meldframe_http::live::LiveConfig;
use meldframe_http::{Config, DevTokens, Rate};
use meldframe_module::{Module, Registrar, RiskTier};
use meldframe_protocol::Command;
use meldframe_server::{Server, SharedServer};
use serde_json::{Value, json};
use std::net::SocketAddr;
use std::sync::Arc;
use tokio_tungstenite::tungstenite::{Error as WsError, Message, client::IntoClientRequest};

/// No kind is listed for this one: it is an agent.
pub const AGENT: &str = "agent-token-aaaaaaaa-1";
pub const WEB: &str = "web-token-bbbbbbbbbbbb-2";
pub const DESKTOP: &str = "desktop-token-cccccc-3";

pub struct Painter;
impl Module for Painter {
    fn name(&self) -> &'static str {
        "painter"
    }
    fn register(&self, r: &mut Registrar) {
        r.agent_tool("paint", "Paint a node.", RiskTier::Change);
    }
}

/// The server with the REST, `/v1/ws`, live, snapshot and MCP routes over one shared state, with the `tweak` of the
/// test applied to its configuration (the budgets are wide, so a budget a test checks is one it sets itself).
pub async fn serve_with(tweak: impl FnOnce(&mut Config)) -> SocketAddr {
    let live = meldframe_server::Config {
        window: 8,
        queue: 8,
        max_streams: 8,
        heartbeat_ms: 60_000,
        dead_after_ms: 120_000,
        stall_ms: 600_000,
    };
    let server = Server::assemble_with(vec![Box::new(Painter)]).with_live(live, 8);
    let source = Arc::new(SharedServer::new(server));
    let tokens = DevTokens::parse(&format!(
        "{AGENT}:ws_1:agent:a,{WEB}:ws_1:user:w,{DESKTOP}:ws_1:user:d"
    ))
    .unwrap()
    .with_kinds(&format!("{WEB}=web,{DESKTOP}=desktop"))
    .unwrap();
    let mut config = Config {
        per_client: Rate {
            burst: 10_000,
            per_second: 10_000,
        },
        per_principal: Rate {
            burst: 10_000,
            per_second: 10_000,
        },
        ..Config::default()
    };
    tweak(&mut config);
    let clock = config.clock.clone();
    let state = meldframe_http::shared(Arc::new(tokens), source.clone(), config);
    let (live, timer) =
        meldframe_http::live::routes(state.clone(), source.clone(), LiveConfig::default(), clock);
    tokio::spawn(timer.run());
    let app = meldframe_http::routes(state.clone())
        .merge(live)
        .merge(meldframe_http::snapshot::routes(
            state.clone(),
            source.clone(),
        ))
        .merge(meldframe_http::mcp::routes(
            state,
            source,
            meldframe_http::mcp::McpConfig::default(),
        ));
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let addr = listener.local_addr().unwrap();
    let make = app.into_make_service_with_connect_info::<SocketAddr>();
    tokio::spawn(async move { axum::serve(listener, make).await.unwrap() });
    addr
}

pub fn add(key: &str, id: &str) -> Value {
    let node = serde_json::from_value(json!({"id": id, "type": "frame"})).unwrap();
    let command = Command::AddNode { node, index: None };
    json!({"key": key, "command": serde_json::to_value(command).unwrap()})
}

/// What a call got: the status and the body of the answer.
pub type Answer = (u16, Value);

pub async fn answer(r: reqwest::Response) -> Answer {
    let status = r.status().as_u16();
    (status, r.json().await.unwrap_or_default())
}

/// A REST write of one op, as `token`, with `extra` headers and `query` that no rule reads.
pub async fn rest(addr: SocketAddr, token: &str, extra: &[(&str, &str)], query: &str) -> Answer {
    let mut req = reqwest::Client::new()
        .post(format!("http://{addr}/v1/files/file_a/tools/paint{query}"))
        .bearer_auth(token)
        .json(&json!({"ops": [add("k1", &format!("n_{}", &token[..4]))]}));
    for (k, v) in extra {
        req = req.header(*k, *v);
    }
    answer(req.send().await.unwrap()).await
}

/// The snapshot route, a second route that goes through the same resolution.
pub async fn snapshot(addr: SocketAddr, token: &str) -> Answer {
    let r = reqwest::Client::new()
        .get(format!("http://{addr}/v1/files/file_a"))
        .bearer_auth(token)
        .send()
        .await
        .unwrap();
    answer(r).await
}

/// `initialize` on `/mcp`: the answer of the gate in front of the MCP service.
pub async fn mcp_post(addr: SocketAddr, token: &str, extra: &[(&str, &str)]) -> Answer {
    let init = json!({"jsonrpc": "2.0", "id": 1, "method": "initialize", "params": {
        "protocolVersion": "2025-11-25", "capabilities": {},
        "clientInfo": {"name": "t", "version": "1"}}});
    let mut req = reqwest::Client::new()
        .post(format!("http://{addr}/mcp"))
        .bearer_auth(token)
        .header("accept", "application/json, text/event-stream")
        .json(&init);
    for (k, v) in extra {
        req = req.header(*k, *v);
    }
    answer(req.send().await.unwrap()).await
}

pub fn ws_request(
    addr: SocketAddr,
    path: &str,
    token: &str,
    extra: &[(&str, &str)],
) -> tokio_tungstenite::tungstenite::handshake::client::Request {
    let mut req = format!("ws://{addr}{path}").into_client_request().unwrap();
    req.headers_mut()
        .insert("authorization", format!("Bearer {token}").parse().unwrap());
    for (k, v) in extra {
        let name =
            tokio_tungstenite::tungstenite::http::HeaderName::from_bytes(k.as_bytes()).unwrap();
        req.headers_mut().insert(name, v.parse().unwrap());
    }
    req
}

/// A socket on `path`, or the answer the handshake got.
pub async fn socket(
    addr: SocketAddr,
    path: &str,
    token: &str,
    extra: &[(&str, &str)],
) -> Result<Ws, Answer> {
    match tokio_tungstenite::connect_async(ws_request(addr, path, token, extra)).await {
        Ok((ws, _)) => Ok(ws),
        Err(WsError::Http(res)) => {
            let body = res.body().clone().unwrap_or_default();
            Err((
                res.status().as_u16(),
                serde_json::from_slice(&body).unwrap_or_default(),
            ))
        }
        Err(other) => panic!("the handshake failed in another way: {other}"),
    }
}

pub type Ws =
    tokio_tungstenite::WebSocketStream<tokio_tungstenite::MaybeTlsStream<tokio::net::TcpStream>>;

pub async fn next_json(ws: &mut Ws) -> Value {
    loop {
        match ws.next().await.unwrap().unwrap() {
            Message::Text(t) => return serde_json::from_str(t.as_str()).unwrap(),
            Message::Ping(_) | Message::Pong(_) => {}
            other => panic!("unexpected {other:?}"),
        }
    }
}

/// One write over the submit socket: the status of its reply frame.
pub async fn submit_status(ws: &mut Ws) -> u64 {
    let frame = json!({"id": "1", "tool": "paint", "file": "file_a", "ops": [add("k9", "n9")]});
    ws.send(Message::text(frame.to_string())).await.unwrap();
    next_json(ws).await["status"].as_u64().unwrap()
}

/// The snapshot route with `extra` headers.
pub async fn snapshot_with(addr: SocketAddr, token: &str, extra: &[(&str, &str)]) -> Answer {
    let mut req = reqwest::Client::new()
        .get(format!("http://{addr}/v1/files/file_a"))
        .bearer_auth(token);
    for (k, v) in extra {
        req = req.header(*k, *v);
    }
    answer(req.send().await.unwrap()).await
}
