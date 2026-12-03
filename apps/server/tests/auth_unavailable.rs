//! An authenticator that cannot answer (ADR-0022, slice 2b): REST, the `/v1/ws` upgrade and `/mcp` all say 503
//! `unavailable` (retryable, no challenge, no reason in the body), never 401, so a client keeps a good credential
//! through an outage and uses it again once the provider is back. The routes that have not moved to the
//! asynchronous seam yet (slice 2c) get the same answer from an authenticator that answers at once, and from one
//! that does not, in bounded time.

mod http_common;

use axum::{Router, body::Body, http::Request, response::Response};
use http_common::{Fake, TOKEN, add, body, config, json, post};
use meldframe_host::Principal;
use meldframe_http::mcp::McpConfig;
use meldframe_http::{
    AsyncAuthenticator, AuthError, AuthFuture, Credential, Identity, router,
    router_with_mcp_config, shared,
};
use meldframe_server::{Server, SharedServer};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use tower::ServiceExt;

/// The provider's reason: it names a host, so a test can see that it never reaches a caller.
const WHY: &str = "jwks at 10.0.0.7 timed out";

/// Answers [`AuthError::Unavailable`] while `down` is set, and the principal of [`TOKEN`] otherwise.
struct Flaky {
    down: AtomicBool,
}

impl AsyncAuthenticator for Flaky {
    fn authenticate_async<'a>(&'a self, credential: Credential<'a>) -> AuthFuture<'a> {
        let answer = if self.down.load(Ordering::SeqCst) {
            Err(AuthError::Unavailable(WHY.into()))
        } else if credential.as_bearer() == Some(TOKEN) {
            Ok(Identity::new(Principal::new("ws_1", "agent:alpha")))
        } else {
            Err(AuthError::Unauthenticated)
        };
        Box::pin(std::future::ready(answer))
    }
}

/// Never answers: the provider accepted the call and went quiet.
struct Silent;

impl AsyncAuthenticator for Silent {
    fn authenticate_async<'a>(&'a self, _: Credential<'a>) -> AuthFuture<'a> {
        Box::pin(std::future::pending())
    }
}

/// Answers [`TOKEN`] after it has given the executor a turn, as a provider over the network does.
struct Later;

impl AsyncAuthenticator for Later {
    fn authenticate_async<'a>(&'a self, credential: Credential<'a>) -> AuthFuture<'a> {
        Box::pin(async move {
            tokio::task::yield_now().await;
            match credential.as_bearer() {
                Some(TOKEN) => Ok(Identity::new(Principal::new("ws_1", "agent:alpha"))),
                _ => Err(AuthError::Unauthenticated),
            }
        })
    }
}

fn flaky(down: bool) -> Arc<Flaky> {
    Arc::new(Flaky {
        down: AtomicBool::new(down),
    })
}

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
    let app = router(flaky(true), fake.clone(), config());
    let res = app
        .oneshot(post("paint", Some(TOKEN), body(vec![add("k", "a")])))
        .await
        .unwrap();
    assert_unavailable(refusal(res).await, "REST");
    assert_eq!(fake.calls(), 0, "nothing reaches the submitter");
}

#[tokio::test]
async fn the_ws_upgrade_says_503_unavailable_when_the_authenticator_cannot_answer() {
    let app = router(flaky(true), Fake::ok(), config());
    let res = app.oneshot(ws_get(TOKEN)).await.unwrap();
    assert_unavailable(refusal(res).await, "/v1/ws");
}

#[tokio::test]
async fn mcp_says_503_unavailable_when_the_authenticator_cannot_answer() {
    let res = mcp_app(flaky(true)).oneshot(mcp_post(TOKEN)).await.unwrap();
    assert_unavailable(refusal(res).await, "/mcp");
}

/// An outage is not a verdict on the credential: the same token works when the provider is back, and a wrong one is
/// still 401 with its challenge while it is up.
#[tokio::test]
async fn the_same_credential_works_again_when_the_provider_is_back() {
    let auth = flaky(true);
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

/// The routes of slice 2c still call `Shared::principal`: it takes the answer of an authenticator that is ready, so
/// an outage is a 503 there too.
#[tokio::test]
async fn the_synchronous_principal_is_unavailable_too_for_an_authenticator_that_is_ready_with_it() {
    let s = shared(flaky(true), Fake::ok(), config());
    let mut h = axum::http::HeaderMap::new();
    h.insert("authorization", format!("Bearer {TOKEN}").parse().unwrap());
    let reply = s.principal(&h).unwrap_err();
    assert_unavailable(
        refusal(axum::response::IntoResponse::into_response(reply)).await,
        "principal",
    );
}

/// An authenticator that never answers must not hang a route that has not moved: the synchronous path asks once and
/// says 503 `unavailable` when there is no answer yet. A provider that is really asynchronous makes those routes
/// unavailable until slice 2c moves them, which is why 2c follows at once.
#[tokio::test]
async fn the_synchronous_principal_does_not_wait_for_a_silent_authenticator() {
    let s = shared(Arc::new(Silent), Fake::ok(), config());
    let mut h = axum::http::HeaderMap::new();
    h.insert("authorization", format!("Bearer {TOKEN}").parse().unwrap());
    let reply = s.principal(&h).unwrap_err();
    assert_unavailable(
        refusal(axum::response::IntoResponse::into_response(reply)).await,
        "principal",
    );
}
