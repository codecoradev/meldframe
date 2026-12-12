//! A router with the shapes the real one has (a template with a parameter, a handler that resolves a credential, one
//! that fails, a route that is not there) behind the access log, and a request that carries a secret in every place a
//! request can.

#![allow(dead_code, reason = "each test file uses part of this")]

use axum::Router;
use axum::body::Body;
use axum::http::{Request, Response, StatusCode};
use axum::routing::{get, post};
use meldframe_http_observe::{
    Capture, Format, Level, Metrics, PrincipalKind, apply, note_principal, subscriber,
};
use std::sync::Arc;
use tower::ServiceExt;

pub const SECRETS: [&str; 9] = [
    "SECRET-FILE-name-91",
    "SECRET-QUERY-92",
    "SECRET-BEARER-93",
    "SECRET-COOKIE-94",
    "SECRET-BODY-95",
    "SECRET-ID-96",
    "SECRET-METHOD",
    "secret.person@example.com",
    "SECRET-SUBJECT-97",
];

pub fn router(metrics: Arc<Metrics>) -> Router {
    let routes = Router::new()
        .route("/v1/health", get(|| async { "ok" }))
        .route(
            "/v1/files/{file}",
            post(|| async {
                // The way the server's `identify` does it: after an await, so the point is not the first poll.
                tokio::task::yield_now().await;
                note_principal(PrincipalKind::Agent);
                StatusCode::OK
            }),
        )
        .route(
            "/v1/session",
            get(|| async {
                note_principal(PrincipalKind::Person);
                StatusCode::OK
            }),
        )
        .route(
            "/v1/boom",
            get(|| async { StatusCode::INTERNAL_SERVER_ERROR }),
        )
        .route("/v1/slow", get(|| async { StatusCode::TOO_MANY_REQUESTS }));
    apply(routes, metrics)
}

/// Sends `request` through `app` with a log of `level` and `format` installed for this thread, and returns the response
/// and what was logged. The test runs on a current-thread runtime, so the thread's subscriber sees the whole request.
pub async fn send(
    app: &Router,
    level: Level,
    format: Format,
    request: Request<Body>,
) -> (Response<Body>, String) {
    let capture = Capture::new();
    let _guard = tracing::subscriber::set_default(subscriber(level, format, capture.clone()));
    let response = app
        .clone()
        .oneshot(request)
        .await
        .expect("the router answers");
    (response, capture.text())
}
