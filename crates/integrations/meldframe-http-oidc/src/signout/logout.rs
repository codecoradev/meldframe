//! `POST /v1/session/logout`: a person signs out of this session, or of every session (ADR-0022, "Logout and revocation
//! end the sockets").
//!
//! The request is a page's: the cookie names the session and the `Origin` must be this server's, checked before the
//! body is read. The body is empty (this session) or `{"all": true}` (every session of the person, "sign out
//! everywhere"; `{"all": false}` is this session), at most 64 bytes, as `application/json`, a JSON object with no other
//! member and none twice. Every session that ends is ended in the store and then in the authenticator, which tells the
//! bus, so its open sockets close with 4401.
//!
//! Where the ADR is silent: signing out of this session is idempotent (a cookie that names no live session, or no
//! cookie, is a `204` that ends nothing and clears the cookie), while `all` needs a live session to know whose sessions
//! to end, so a cookie that names none is `401 unauthenticated` (and is cleared). A store that cannot answer is `503`
//! and clears nothing, so the page can send the same request again. A `204` carries `Set-Cookie` that clears the
//! session cookie and no body.

use super::body::{self, JSON};
use super::routes::Out;
use crate::signin::reply;
use crate::signin::{cookies, sign_out};
use axum::body::Body;
use axum::http::{HeaderValue, Request, StatusCode, header};
use axum::response::Response;
use meldframe_http::peer;
use meldframe_identity::{IdentityStore, SessionName};
use std::sync::Arc;

/// The most the body of a logout may be: `{"all": true}` and some room.
const MAX_BODY: u64 = 64;

/// The route.
pub(super) async fn logout<S: IdentityStore + Send + 'static>(
    out: Arc<Out<S>>,
    req: Request<Body>,
) -> Response {
    let svc = &out.svc;
    if let Err(wait) = out.logout_window.check(&peer(&req)) {
        return reply::rate_limited(wait);
    }
    if !svc.comes_from_our_page(req.headers()) {
        return reply::origin_not_allowed();
    }
    if body::declared_over(req.headers(), MAX_BODY) {
        return body::too_large();
    }
    let (parts, body) = req.into_parts();
    let bytes = match body::read(body, MAX_BODY as usize).await {
        Ok(bytes) => bytes,
        Err(refusal) => return *refusal,
    };
    let all = match wants_all(&parts.headers, &bytes) {
        Ok(all) => all,
        Err(refusal) => return *refusal,
    };
    let cookie = svc.session_cookie(&parts.headers);
    let ended = if all {
        everywhere(&out, cookie).await
    } else {
        // The store could not answer: nothing was ended, so the cookie stays and the page sends the request again.
        match svc.end_session_of(cookie, "signed_out").await {
            true => Ok(()),
            false => Err(body::unavailable()),
        }
    };
    match ended {
        Ok(()) => cleared(svc.config.public_origin.clone()),
        Err(refusal) => refusal,
    }
}

/// Whether the body asks to end every session: an empty body does not, and a body that is anything but one JSON object
/// with the one member `all`, a boolean, is refused.
fn wants_all(headers: &axum::http::HeaderMap, bytes: &[u8]) -> Result<bool, Box<Response>> {
    if bytes.is_empty() {
        return Ok(false);
    }
    if !body::media_is(headers, JSON) {
        return Err(Box::new(body::unsupported_media_type()));
    }
    let not_logout = || {
        Box::new(body::bad_request(
            "the body is not {\"all\": true} or {\"all\": false}",
        ))
    };
    let members = meldframe_oidc::strict_object(bytes).ok_or_else(not_logout)?;
    match (members.len(), members.get("all")) {
        (1, Some(serde_json::Value::Bool(all))) => Ok(*all),
        _ => Err(not_logout()),
    }
}

/// Ends every session of the person whose live session the cookie names.
async fn everywhere<S: IdentityStore + Send + 'static>(
    out: &Out<S>,
    cookie: Option<&str>,
) -> Result<(), Response> {
    let svc = &out.svc;
    let Some(cookie) = cookie else {
        return Err(not_signed_in(svc.config.public_origin.clone()));
    };
    let name = SessionName::of(cookie);
    let (now, limits) = (svc.now_ms(), svc.config.limits);
    let done = svc
        .with_store(move |s| match s.find_session(&name, now, &limits)? {
            None => Ok(None),
            Some(session) => {
                let ended = s.end_sessions_of(&session.person, now)?;
                Ok(Some((session.person, session.workspace, ended)))
            }
        })
        .await;
    match done {
        Err(_) => Err(body::unavailable()),
        Ok(None) => Err(not_signed_in(svc.config.public_origin.clone())),
        Ok(Some((person, workspace, ended))) => {
            for name in &ended {
                svc.auth.revoke(&name.session_ref());
            }
            svc.record(sign_out("signed_out_everywhere", &person, &workspace))
                .await;
            Ok(())
        }
    }
}

/// `204`, clearing the session cookie.
fn cleared(public: meldframe_auth::PublicOrigin) -> Response {
    let mut response = Response::new(Body::empty());
    *response.status_mut() = StatusCode::NO_CONTENT;
    response
        .headers_mut()
        .append(header::SET_COOKIE, cookies::session_clear(&public));
    response
}

/// `401` for a request that needs a live session and has none; the cookie it sent, if any, is cleared.
fn not_signed_in(public: meldframe_auth::PublicOrigin) -> Response {
    let mut response = reply::error(
        StatusCode::UNAUTHORIZED,
        "unauthenticated",
        "there is no signed-in session to end; sign in again",
        false,
    );
    let clear: HeaderValue = cookies::session_clear(&public);
    response.headers_mut().append(header::SET_COOKIE, clear);
    response
}
