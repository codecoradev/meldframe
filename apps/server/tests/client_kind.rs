//! The client kind (E8.1.8, U12): the server reads it from the credential it holds, never from anything the caller
//! sends, and refuses a kind it does not accept at the one place a principal is resolved, so REST, MCP and both
//! WebSocket routes answer the same. The real server behind a real listener, a real MCP client and real sockets.

use futures_util::{SinkExt, StreamExt};
use meldframe_host::AcceptedKinds;
use meldframe_http::live::LiveConfig;
use meldframe_http::{Config, DevTokens, Rate};
use meldframe_module::{Module, Registrar, RiskTier};
use meldframe_protocol::Command;
use meldframe_server::{Server, SharedServer};
use rmcp::{
    ClientServiceExt,
    model::{CallToolRequestParams, ClientConfig},
    service::ClientLifecycleMode,
    transport::{
        StreamableHttpClientTransport, streamable_http_client::StreamableHttpClientTransportConfig,
    },
};
use serde_json::{Value, json};
use std::net::SocketAddr;
use std::sync::Arc;
use tokio_tungstenite::tungstenite::{Error as WsError, Message, client::IntoClientRequest};

/// No kind is listed for this one: it is an agent.
const AGENT: &str = "agent-token-aaaaaaaa-1";
const WEB: &str = "web-token-bbbbbbbbbbbb-2";
const DESKTOP: &str = "desktop-token-cccccc-3";

struct Painter;
impl Module for Painter {
    fn name(&self) -> &'static str {
        "painter"
    }
    fn register(&self, r: &mut Registrar) {
        r.agent_tool("paint", "Paint a node.", RiskTier::Change);
    }
}

/// The server with the REST, `/v1/ws`, live, snapshot and MCP routes over one shared state, accepting `accepted`
/// (a list as `MELDFRAME_CLIENT_KINDS` writes it) or, with `None`, the default.
async fn serve(accepted: Option<&str>) -> SocketAddr {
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
    if let Some(list) = accepted {
        config.client_kinds = AcceptedKinds::parse(list).unwrap();
    }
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

fn add(key: &str, id: &str) -> Value {
    let node = serde_json::from_value(json!({"id": id, "type": "frame"})).unwrap();
    let command = Command::AddNode { node, index: None };
    json!({"key": key, "command": serde_json::to_value(command).unwrap()})
}

/// What a call got: the status and the body of the answer.
type Answer = (u16, Value);

async fn answer(r: reqwest::Response) -> Answer {
    let status = r.status().as_u16();
    (status, r.json().await.unwrap_or_default())
}

/// A REST write of one op, as `token`, with `extra` headers and `query` that no rule reads.
async fn rest(addr: SocketAddr, token: &str, extra: &[(&str, &str)], query: &str) -> Answer {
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
async fn snapshot(addr: SocketAddr, token: &str) -> Answer {
    let r = reqwest::Client::new()
        .get(format!("http://{addr}/v1/files/file_a"))
        .bearer_auth(token)
        .send()
        .await
        .unwrap();
    answer(r).await
}

/// `initialize` on `/mcp`: the answer of the gate in front of the MCP service.
async fn mcp_post(addr: SocketAddr, token: &str, extra: &[(&str, &str)]) -> Answer {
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

fn ws_request(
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
async fn socket(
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

type Ws =
    tokio_tungstenite::WebSocketStream<tokio_tungstenite::MaybeTlsStream<tokio::net::TcpStream>>;

async fn next_json(ws: &mut Ws) -> Value {
    loop {
        match ws.next().await.unwrap().unwrap() {
            Message::Text(t) => return serde_json::from_str(t.as_str()).unwrap(),
            Message::Ping(_) | Message::Pong(_) => {}
            other => panic!("unexpected {other:?}"),
        }
    }
}

/// One write over the submit socket: the status of its reply frame.
async fn submit_status(ws: &mut Ws) -> u64 {
    let frame = json!({"id": "1", "tool": "paint", "file": "file_a", "ops": [add("k9", "n9")]});
    ws.send(Message::text(frame.to_string())).await.unwrap();
    next_json(ws).await["status"].as_u64().unwrap()
}

/// `whoami` through a real MCP client.
async fn whoami(addr: SocketAddr, token: &str) -> Value {
    let transport = StreamableHttpClientTransport::from_config(
        StreamableHttpClientTransportConfig::with_uri(format!("http://{addr}/mcp"))
            .auth_header(token),
    );
    let client = ClientConfig::default()
        .serve_with_lifecycle(
            transport,
            ClientLifecycleMode::Auto {
                preferred_versions: vec![rmcp::model::ProtocolVersion::V_2026_07_28],
                legacy_version: Some(rmcp::model::ProtocolVersion::V_2025_11_25),
            },
        )
        .await
        .expect("the client connects");
    let res = client
        .call_tool(CallToolRequestParams::new("whoami"))
        .await
        .unwrap();
    res.structured_content.expect("a structured body")
}

/// The refusal every transport gives for a kind the server does not accept.
fn assert_kind_refused(got: &Answer, kind: &str, what: &str) {
    let (status, body) = got;
    assert_eq!(*status, 403, "{what}: {body}");
    let e = &body["error"];
    assert_eq!(e["code"], "client_kind_refused", "{what}: {body}");
    let message = e["message"].as_str().unwrap_or_default();
    assert!(
        message.contains(kind),
        "{what}: the message names the kind: {message}"
    );
    assert!(
        message.contains("accept"),
        "{what}: the message says why: {message}"
    );
    assert_eq!(e["retryable"], false, "{what}");
}

#[tokio::test]
async fn a_desktop_credential_is_accepted_only_when_desktop_is_listed() {
    let addr = serve(Some("web,agent")).await;
    // Refused on every transport, with the same code and message.
    assert_kind_refused(&rest(addr, DESKTOP, &[], "").await, "desktop", "REST");
    assert_kind_refused(&snapshot(addr, DESKTOP).await, "desktop", "snapshot");
    assert_kind_refused(&mcp_post(addr, DESKTOP, &[]).await, "desktop", "MCP");
    for path in ["/v1/ws", "/v1/live/file_a"] {
        let got = socket(addr, path, DESKTOP, &[])
            .await
            .map(|_| ())
            .unwrap_err();
        assert_kind_refused(&got, "desktop", path);
    }
    // The kinds that are listed are served, and a refusal wrote nothing.
    assert_eq!(rest(addr, WEB, &[], "").await.0, 200);
    assert_eq!(rest(addr, AGENT, &[("x-case", "agent")], "").await.0, 200);
    let seen = snapshot(addr, AGENT).await;
    assert_eq!(seen.0, 200, "{}", seen.1);
    assert_eq!(
        seen.1["nodes"].as_array().map(Vec::len),
        Some(2),
        "the web and the agent writes landed, the refused desktop one did not"
    );

    // The same credential once desktop is listed, on every transport.
    let addr = serve(Some("web,desktop")).await;
    assert_eq!(rest(addr, DESKTOP, &[], "").await.0, 200);
    assert_eq!(snapshot(addr, DESKTOP).await.0, 200);
    assert_eq!(mcp_post(addr, DESKTOP, &[]).await.0, 200);
    let mut submit = socket(addr, "/v1/ws", DESKTOP, &[])
        .await
        .map_err(|a| a.1)
        .unwrap();
    assert_eq!(submit_status(&mut submit).await, 200);
    let mut live = socket(addr, "/v1/live/file_a", DESKTOP, &[])
        .await
        .map_err(|a| a.1)
        .unwrap();
    assert_eq!(next_json(&mut live).await["type"], "subscribed");
    // The list is a setting for every kind: an agent is refused here, a desktop is not.
    assert_kind_refused(
        &rest(addr, AGENT, &[], "").await,
        "agent",
        "agent under web,desktop",
    );
}

#[tokio::test]
async fn a_server_with_no_list_accepts_every_kind() {
    let addr = serve(None).await;
    for token in [AGENT, WEB, DESKTOP] {
        assert_eq!(rest(addr, token, &[], "").await.0, 200, "{token}");
        assert_eq!(mcp_post(addr, token, &[]).await.0, 200, "{token}");
    }
}

#[tokio::test]
async fn a_token_the_server_does_not_know_is_unauthenticated_and_learns_nothing_of_the_list() {
    let addr = serve(Some("web")).await;
    for got in [
        rest(addr, "nope-nope-nope-nope", &[], "").await,
        mcp_post(addr, "nope-nope-nope-nope", &[]).await,
    ] {
        assert_eq!(got.0, 401, "{}", got.1);
        assert_eq!(got.1["error"]["code"], "unauthenticated");
    }
}

/// What a caller can claim: a header, a query, a user agent, a JSON field. None of it reaches the decision.
const FORGED: &[(&str, &str)] = &[
    ("x-meldframe-client-kind", "desktop"),
    ("x-client-kind", "desktop"),
    ("user-agent", "Meldframe-Desktop/1.0 (macOS)"),
    ("origin", "app://meldframe-desktop"),
    ("sec-ch-ua-platform", "\"macOS\""),
];

#[tokio::test]
async fn a_forged_kind_changes_nothing() {
    // An agent that claims to be desktop is still an agent, and a desktop that claims to be an agent is still desktop.
    let addr = serve(Some("web,agent")).await;
    let got = rest(
        addr,
        DESKTOP,
        &[
            ("x-meldframe-client-kind", "agent"),
            ("user-agent", "curl/8"),
        ],
        "?kind=agent&client=agent",
    )
    .await;
    assert_kind_refused(&got, "desktop", "a desktop that claims agent");
    assert_kind_refused(
        &mcp_post(addr, DESKTOP, &[("x-meldframe-client-kind", "web")]).await,
        "desktop",
        "MCP",
    );
    let got = socket(
        addr,
        "/v1/ws",
        DESKTOP,
        &[("x-meldframe-client-kind", "web")],
    )
    .await
    .map(|_| ())
    .unwrap_err();
    assert_kind_refused(&got, "desktop", "submit socket");
    let got = socket(
        addr,
        "/v1/live/file_a?kind=web",
        DESKTOP,
        &[("user-agent", "Mozilla/5.0")],
    )
    .await
    .map(|_| ())
    .unwrap_err();
    assert_kind_refused(&got, "desktop", "live socket");

    let addr = serve(Some("desktop")).await;
    assert_kind_refused(
        &rest(addr, AGENT, FORGED, "?kind=desktop&clientKind=desktop").await,
        "agent",
        "REST",
    );
    assert_kind_refused(&mcp_post(addr, AGENT, FORGED).await, "agent", "MCP");
    for path in ["/v1/ws?kind=desktop", "/v1/live/file_a?kind=desktop"] {
        let got = socket(addr, path, AGENT, FORGED)
            .await
            .map(|_| ())
            .unwrap_err();
        assert_kind_refused(&got, "agent", path);
    }
    // Nothing was written: the file does not exist.
    assert_eq!(snapshot(addr, DESKTOP).await.0, 404);
}

#[tokio::test]
async fn a_kind_field_in_a_body_or_an_argument_is_not_a_field_of_the_call() {
    let addr = serve(None).await;
    let r = reqwest::Client::new()
        .post(format!("http://{addr}/v1/files/file_a/tools/paint"))
        .bearer_auth(AGENT)
        .json(&json!({"ops": [add("k1", "n1")], "clientKind": "desktop", "kind": "desktop"}))
        .send()
        .await
        .unwrap();
    let (status, body) = answer(r).await;
    assert_eq!(
        (status, body["error"]["code"].as_str()),
        (400, Some("bad_request")),
        "{body}"
    );
    assert_eq!(snapshot(addr, AGENT).await.0, 404, "nothing was written");
}

#[tokio::test]
async fn whoami_shows_the_kind_of_the_credential_and_no_claim_changes_it() {
    let addr = serve(None).await;
    assert_eq!(
        whoami(addr, AGENT).await["clientKind"],
        "agent",
        "a token with no kind is an agent"
    );
    assert_eq!(whoami(addr, WEB).await["clientKind"], "web");
    let desktop = whoami(addr, DESKTOP).await;
    assert_eq!(desktop["clientKind"], "desktop");
    assert_eq!(desktop["actor"], "user:d");
    // The same call with a header that claims another kind: the answer is the same.
    let transport = StreamableHttpClientTransport::from_config(
        StreamableHttpClientTransportConfig::with_uri(format!("http://{addr}/mcp"))
            .auth_header(DESKTOP)
            .custom_headers(
                [(
                    "x-meldframe-client-kind".parse().unwrap(),
                    "web".parse().unwrap(),
                )]
                .into_iter()
                .collect(),
            ),
    );
    let client = ClientConfig::default()
        .serve_with_lifecycle(
            transport,
            ClientLifecycleMode::Auto {
                preferred_versions: vec![rmcp::model::ProtocolVersion::V_2026_07_28],
                legacy_version: Some(rmcp::model::ProtocolVersion::V_2025_11_25),
            },
        )
        .await
        .unwrap();
    let res = client
        .call_tool(CallToolRequestParams::new("whoami"))
        .await
        .unwrap();
    assert_eq!(res.structured_content.unwrap()["clientKind"], "desktop");
}
