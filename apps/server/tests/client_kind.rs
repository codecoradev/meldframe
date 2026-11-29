//! The client kind (E8.1.8, U12): the server reads it from the credential it holds, never from anything the caller
//! sends, and refuses a kind it does not accept at the one place a principal is resolved, so REST, MCP and both
//! WebSocket routes answer the same. The real server behind a real listener, a real MCP client and real sockets.

mod client_support;

use client_support::*;
use meldframe_host::AcceptedKinds;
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

/// The server accepting `accepted` (a list as `MELDFRAME_CLIENT_KINDS` writes it) or, with `None`, the default.
async fn serve(accepted: Option<&str>) -> SocketAddr {
    serve_with(|config| {
        if let Some(list) = accepted {
            config.client_kinds = AcceptedKinds::parse(list).unwrap();
        }
    })
    .await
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
