//! An authenticator that cannot answer (ADR-0022, slice 2b): REST, the `/v1/ws` upgrade and `/mcp` all say 503
//! `unavailable` (retryable, no challenge, no reason in the body), never 401, so a client keeps a good credential
//! through an outage and uses it again once the provider is back. The satellite routes say the same; they are in
//! `auth_satellites.rs`.

mod http_common;

use axum::{Router, body::Body, http::Request, response::Response};
use http_common::{
    Fake, Flaky, Later, Silent, TOKEN, add, body, config, json, post, quick, within,
};
use meldframe_http::mcp::McpConfig;
use meldframe_http::{AsyncAuthenticator, router, router_with_mcp_config};
use meldframe_server::{Server, SharedServer};
use std::sync::Arc;
use std::sync::atomic::Ordering;
use tower::ServiceExt;

fn mcp_app(auth: Arc<dyn AsyncAuthenticator>) -> Router {
    let reader = Arc::new(SharedServer::new(Server::assemble()));
    router_with_mcp_config(auth, Fake::ok(), reader, config(), McpConfig::default())
}

fn mcp_post(token: &str) -> Request<Body> {
    Request::post("/mcp")
        .header("authorization", format!("Bearer {token}"))
        .header("content-type", "application/json")
        .header("accept", "application/json, text/event-stream")
        .body(Body::from("{}"))
        .unwrap()
}

fn ws_get(token: &str) -> Request<Body> {
    Request::get("/v1/ws")
        .header("authorization", format!("Bearer {token}"))
        .header("connection", "upgrade")
        .header("upgrade", "websocket")
        .header("sec-websocket-version", "13")
        .header("sec-websocket-key", "dGhlIHNhbXBsZSBub25jZQ==")
        .body(Body::empty())
        .unwrap()
}

/// The status, whether a challenge came with it, and the body of a refusal, which must hold no reason.
async fn refusal(res: Response) -> (u16, bool, serde_json::Value) {
    let challenged = res.headers().contains_key("www-authenticate");
    let (status, v) = json(res).await;
    assert!(
        !v.to_string().contains("10.0.0.7"),
        "the reason leaked: {v}"
    );
    (status, challenged, v)
}

fn assert_unavailable((status, challenged, v): (u16, bool, serde_json::Value), route: &str) {
    assert_eq!(status, 503, "{route}");
    assert!(!challenged, "{route}: an outage carries no challenge");
    assert_eq!(v["error"]["code"], "unavailable", "{route}");
    assert_eq!(v["error"]["retryable"], true, "{route}");
}

#[tokio::test]
async fn rest_says_503_unavailable_when_the_authenticator_cannot_answer() {
    let fake = Fake::ok();
    let app = router(Flaky::new(true), fake.clone(), config());
    let res = app
        .oneshot(post("paint", Some(TOKEN), body(vec![add("k", "a")])))
        .await
        .unwrap();
    assert_unavailable(refusal(res).await, "REST");
    assert_eq!(fake.calls(), 0, "nothing reaches the submitter");
}

#[tokio::test]
async fn the_ws_upgrade_says_503_unavailable_when_the_authenticator_cannot_answer() {
    let app = router(Flaky::new(true), Fake::ok(), config());
    let res = app.oneshot(ws_get(TOKEN)).await.unwrap();
    assert_unavailable(refusal(res).await, "/v1/ws");
}

#[tokio::test]
async fn mcp_says_503_unavailable_when_the_authenticator_cannot_answer() {
    let res = mcp_app(Flaky::new(true))
        .oneshot(mcp_post(TOKEN))
        .await
        .unwrap();
    assert_unavailable(refusal(res).await, "/mcp");
}

/// An outage is not a verdict on the credential: the same token works when the provider is back, and a wrong one is
/// still 401 with its challenge while it is up.
#[tokio::test]
async fn the_same_credential_works_again_when_the_provider_is_back() {
    let auth = Flaky::new(true);
    let app = router(auth.clone(), Fake::ok(), config());
    let ask = |app: Router, token: &'static str| async move {
        app.oneshot(post("paint", Some(token), body(vec![add("k", "a")])))
            .await
            .unwrap()
    };
    assert_eq!(ask(app.clone(), TOKEN).await.status(), 503);
    auth.down.store(false, Ordering::SeqCst);
    assert_eq!(ask(app.clone(), TOKEN).await.status(), 200);
    let wrong = refusal(ask(app, "dev-token-alpha-0").await).await;
    assert_eq!((wrong.0, wrong.1), (401, true));
    assert_eq!(wrong.2["error"]["code"], "unauthenticated");
}

/// The three routes wait for the authenticator: one that answers after a turn of the executor is a good caller on each
/// of them. (Were a route still on the synchronous path, it would say 503 here.)
#[tokio::test]
async fn rest_ws_and_mcp_wait_for_an_authenticator_that_answers_later() {
    let app = router(Arc::new(Later), Fake::ok(), config());
    let rest = app
        .clone()
        .oneshot(post("paint", Some(TOKEN), body(vec![add("k", "a")])))
        .await
        .unwrap();
    assert_eq!(rest.status(), 200, "REST");
    // A request that is no upgrade (the test has no connection to take over) is refused as one, after the caller was let in.
    let ws = app.oneshot(ws_get(TOKEN)).await.unwrap();
    assert_eq!(
        refusal(ws).await.2["error"]["code"],
        "bad_request",
        "/v1/ws"
    );
    let mcp = mcp_app(Arc::new(Later))
        .oneshot(mcp_post(TOKEN))
        .await
        .unwrap();
    assert!(![401, 503].contains(&mcp.status().as_u16()), "/mcp");
}

/// A provider that never answers is an outage too, bounded by the call's time limit: 503 `unavailable` on REST, the
/// `/v1/ws` upgrade and `/mcp`, never a hang. The outer limit of `within` turns a regression into a failure.
#[tokio::test]
async fn a_silent_authenticator_is_503_unavailable_on_rest_ws_and_mcp() {
    let fake = Fake::ok();
    let rest = router(Arc::new(Silent), fake.clone(), quick()).oneshot(post(
        "paint",
        Some(TOKEN),
        body(vec![add("k", "a")]),
    ));
    assert_unavailable(refusal(within(rest).await.unwrap()).await, "REST");
    assert_eq!(fake.calls(), 0, "nothing reaches the submitter");
    let ws = router(Arc::new(Silent), Fake::ok(), quick()).oneshot(ws_get(TOKEN));
    assert_unavailable(refusal(within(ws).await.unwrap()).await, "/v1/ws");
    let reader = Arc::new(SharedServer::new(Server::assemble()));
    let mcp = router_with_mcp_config(
        Arc::new(Silent),
        Fake::ok(),
        reader,
        quick(),
        McpConfig::default(),
    )
    .oneshot(mcp_post(TOKEN));
    assert_unavailable(refusal(within(mcp).await.unwrap()).await, "/mcp");
}
