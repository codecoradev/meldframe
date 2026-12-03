//! The router: discovery and the key set, with the layer that carries out the slow and the empty `500` switches
//! before any endpoint runs.

use crate::keys::jwks;
use crate::state::{Fault, Shared};
use axum::Router;
use axum::body::Body;
use axum::extract::{Request, State};
use axum::http::{StatusCode, header};
use axum::middleware::{Next, from_fn_with_state};
use axum::response::{IntoResponse, Response};
use axum::routing::get;
use serde_json::{Value, json};
use std::sync::Arc;

pub(crate) const DISCOVERY: &str = "/.well-known/openid-configuration";
pub(crate) const JWKS: &str = "/jwks.json";

pub(crate) fn router(shared: Arc<Shared>) -> Router {
    Router::new()
        .route(DISCOVERY, get(discovery))
        .route(JWKS, get(key_set))
        .layer(from_fn_with_state(shared.clone(), faults))
        .with_state(shared)
}

/// The slow and the empty `500` switches: every endpoint waits, then answers or fails the same way.
async fn faults(State(shared): State<Arc<Shared>>, request: Request, next: Next) -> Response {
    let (delay, empty_500) = {
        let g = shared.lock();
        (g.delay, g.has(Fault::Empty500))
    };
    if !delay.is_zero() {
        tokio::time::sleep(delay).await;
    }
    if empty_500 {
        return StatusCode::INTERNAL_SERVER_ERROR.into_response();
    }
    next.run(request).await
}

/// A JSON answer that no one may keep.
pub(crate) fn json_reply(status: StatusCode, body: &Value) -> Response {
    let headers = [
        (header::CONTENT_TYPE, "application/json"),
        (header::CACHE_CONTROL, "no-store"),
    ];
    (status, headers, Body::from(body.to_string())).into_response()
}

/// The discovery document. Until the flow endpoints exist it holds the issuer, the key set and the signing algorithm.
async fn discovery(State(shared): State<Arc<Shared>>) -> Response {
    let document = json!({
        "issuer": shared.issuer,
        "jwks_uri": format!("{}{JWKS}", shared.issuer),
        "id_token_signing_alg_values_supported": ["RS256"],
        "subject_types_supported": ["public"],
    });
    json_reply(StatusCode::OK, &document)
}

async fn key_set(State(shared): State<Arc<Shared>>) -> Response {
    let document = jwks(&shared.lock().published);
    let headers = [
        (header::CONTENT_TYPE, "application/json"),
        (header::CACHE_CONTROL, "public, max-age=3600"),
    ];
    (StatusCode::OK, headers, Body::from(document.to_string())).into_response()
}
