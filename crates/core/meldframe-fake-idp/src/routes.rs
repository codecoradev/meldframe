//! The router: discovery, the key set, authorize, token, end-session and the revoke endpoint, with the layer that
//! carries out the slow and the empty `500` switches before any endpoint runs.

use crate::keys::jwks;
use crate::state::{Fault, Shared};
use crate::{endsession, flow, revoke};
use axum::Router;
use axum::body::Body;
use axum::extract::{DefaultBodyLimit, Request, State};
use axum::http::{StatusCode, header};
use axum::middleware::{Next, from_fn_with_state};
use axum::response::{IntoResponse, Response};
use axum::routing::{get, post};
use serde_json::{Value, json};
use std::sync::Arc;

pub(crate) const DISCOVERY: &str = "/.well-known/openid-configuration";
pub(crate) const JWKS: &str = "/jwks.json";
pub(crate) const AUTHORIZE: &str = "/authorize";
pub(crate) const TOKEN: &str = "/token";
pub(crate) const END_SESSION: &str = "/end-session";
pub(crate) const REVOKE: &str = "/grants/revoke";

/// The most a request body may hold: a token request is a few hundred bytes.
const MAX_BODY: usize = 16 * 1024;

pub(crate) fn router(shared: Arc<Shared>) -> Router {
    Router::new()
        .route(DISCOVERY, get(discovery))
        .route(JWKS, get(key_set))
        .route(AUTHORIZE, get(flow::authorize))
        .route(TOKEN, post(flow::token))
        .route(END_SESSION, get(endsession::end_session))
        .route(REVOKE, post(revoke::revoke))
        .layer(DefaultBodyLimit::max(MAX_BODY))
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

async fn discovery(State(shared): State<Arc<Shared>>) -> Response {
    let at = |path: &str| format!("{}{path}", shared.issuer);
    let mut scopes = vec!["openid", "profile", "email", "offline_access"];
    if shared.settings.serve_tier_words {
        scopes.extend([
            meldframe_oidc::SCOPE_READ,
            meldframe_oidc::SCOPE_CHANGE,
            meldframe_oidc::SCOPE_DELETE,
        ]);
    }
    let document = json!({
        "issuer": shared.issuer,
        "authorization_endpoint": at(AUTHORIZE),
        "token_endpoint": at(TOKEN),
        "end_session_endpoint": at(END_SESSION),
        "jwks_uri": at(JWKS),
        "response_types_supported": ["code"],
        "grant_types_supported": ["authorization_code", "refresh_token"],
        "subject_types_supported": ["public"],
        "id_token_signing_alg_values_supported": ["RS256"],
        "scopes_supported": scopes,
        "token_endpoint_auth_methods_supported": ["client_secret_basic", "client_secret_post", "none"],
        "code_challenge_methods_supported": ["S256"],
        "authorization_response_iss_parameter_supported": true,
        "backchannel_logout_supported": true,
        "backchannel_logout_session_supported": true,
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
