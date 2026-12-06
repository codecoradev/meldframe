//! `GET /v1/auth/login` and `POST /v1/auth/login`: begin a login (ADR-0022, "How a person signs in").
//!
//! A login is one record in the store (the state, the nonce and the PKCE verifier, read once), named by the hash of a
//! login cookie that goes back to the browser that began it, and a redirect to the provider's authorization endpoint.
//! The `GET` is a link a person can follow from anywhere and has no side effect on a session. The `POST` is the
//! page's "sign in again": it must come from the page of this server, ends the session the browser has, and then
//! begins a login like the `GET`, so that a browser never holds a session of one person while it signs in as another.
//! Neither takes a body. `return_to` is read from the query and only as a path of this origin ([`ReturnTo`]).

use super::cookies;
use super::entropy::draw;
use super::query;
use super::reply::{self, LoginError};
use super::service::Service;
use axum::body::Body;
use axum::http::{HeaderValue, Method, Request};
use axum::response::Response;
use meldframe_identity::{AttemptSecret, IdentityStore, NewLoginAttempt};
use meldframe_oidc::Attempt;
use std::sync::Arc;

/// The login route, for a `GET` or a `POST` (`post` says which).
pub(crate) async fn login<S: IdentityStore + Send + 'static>(
    svc: Arc<Service<S>>,
    req: Request<Body>,
    post: bool,
) -> Response {
    debug_assert_eq!(post, req.method() == Method::POST);
    if let Err(refusal) = svc.gate(&svc.login_window, &req, "GET, POST") {
        return *refusal;
    }
    if post && !svc.comes_from_our_page(req.headers()) {
        return reply::origin_not_allowed();
    }
    // The cap on logins a client may have begun: counted before anything is ended or written.
    if let Err(wait) = svc.attempt_window.check(&meldframe_http::peer(&req)) {
        return reply::rate_limited(wait);
    }
    let mut cookies_out: Vec<HeaderValue> = Vec::new();
    if post {
        let old = svc.session_cookie(req.headers());
        let _ = svc.end_session_of(old, "signed_out_for_login").await;
        cookies_out.push(cookies::session_clear(&svc.config.public_origin));
    }
    let return_to = query::return_to(req.uri().query());
    match begin(&svc, return_to).await {
        Ok((url, cookie)) => {
            cookies_out.push(cookies::login_set(&svc.config.public_origin, &cookie));
            reply::redirect(&url, cookies_out)
        }
        Err(code) => reply::failed(code, cookies_out),
    }
}

fn unavailable<E>(_: E) -> LoginError {
    LoginError::Unavailable
}

/// Makes the attempt, keeps it and asks the client for the URL. The cookie value is returned with the URL.
async fn begin<S: IdentityStore + Send + 'static>(
    svc: &Service<S>,
    return_to: meldframe_identity::ReturnTo,
) -> Result<(String, String), LoginError> {
    let now_ms = svc.now_ms();
    let entropy = draw::<96>(svc.config.entropy.as_ref()).map_err(unavailable)?;
    let attempt = Attempt::begin(&entropy, now_ms / 1000).map_err(unavailable)?;
    let cookie = draw::<32>(svc.config.entropy.as_ref()).map_err(unavailable)?;
    let secret = AttemptSecret::from_entropy(&cookie).map_err(unavailable)?;
    let record = NewLoginAttempt::new(
        attempt.state(),
        attempt.nonce(),
        attempt.verifier().expose(),
        return_to,
    )
    .map_err(unavailable)?;
    let name = secret.name();
    let kept = name.clone();
    svc.with_store(move |s| s.begin_login(&kept, record, now_ms))
        .await
        .map_err(unavailable)?;
    match svc.client.authorization_url(&attempt).await {
        Ok(url) => Ok((url, secret.cookie().to_owned())),
        Err(error) => {
            // No browser will come back with this attempt: free its slot at once rather than at its expiry.
            let _ = svc.with_store(move |s| s.take_login(&name)).await;
            Err(LoginError::of_client(&error))
        }
    }
}
