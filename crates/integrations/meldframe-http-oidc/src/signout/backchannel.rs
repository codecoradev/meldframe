//! `POST /v1/auth/backchannel-logout`: the identity provider says a person's session there ended (ADR-0022, "Logout and
//! revocation end the sockets"; OpenID Connect Back-Channel Logout 1.0).
//!
//! The one thing that decides is the token, so there is no cookie, no `Origin` and no session: the body is a form with
//! one field, `logout_token`, and nothing else. The token is judged by `meldframe_oidc::verify_logout_token` (the
//! signature, the issuer, the audience, the type `logout+jwt`, the `events` member, no `nonce`, a life of at most 120
//! seconds, a `sub` or a `sid`), then taken once by the replay set, and only then does it say whose sessions end: the
//! ones with its `sid` and, when none matches, every session of its `sub` (the store fails closed). This file is the one
//! place outside `meldframe-oidc` that calls `verify_logout_token`, and `tests/logout_scan.rs` keeps it so.
//!
//! One reading of the clock serves the verification, the replay set and the store. The answers follow the 6-5 note of
//! the ADR: `200` for a first delivery, for a replay (the first delivery ended the sessions, and nothing ends again)
//! and, failing toward sign-out, for a replay set that is full (the token is genuine and fresh, and ending sessions is
//! idempotent); `400` for a token that breaks a rule, is too late or is too far ahead; `503` when the key set cannot be
//! had or the sessions cannot be ended, and then the token is forgotten so that the provider's retry is a first delivery
//! and not a replay.

use super::body::{self, FORM};
use super::routes::Out;
use crate::signin::reply;
use axum::body::Body;
use axum::http::{Request, StatusCode};
use axum::response::Response;
use meldframe_http::peer;
use meldframe_identity::IdentityStore;
use meldframe_identity_pg::{EventKind, NewEvent};
use meldframe_oidc::{AcceptedLogout, LogoutRules, ReplayError, verify_logout_token};
use std::sync::Arc;

/// The most the body may be: a logout token of 8 KiB, the name of the field and room for the encoding of a few bytes.
const MAX_BODY: u64 = 8 * 1024 + 256;

/// The route.
pub(super) async fn backchannel<S: IdentityStore + Send + 'static>(
    out: Arc<Out<S>>,
    req: Request<Body>,
) -> Response {
    if let Err(wait) = out.backchannel_window.check(&peer(&req)) {
        return reply::rate_limited(wait);
    }
    if !body::media_is(req.headers(), FORM) {
        return body::unsupported_media_type();
    }
    if body::declared_over(req.headers(), MAX_BODY) {
        return body::too_large();
    }
    let bytes = match body::read(req.into_body(), MAX_BODY as usize).await {
        Ok(bytes) => bytes,
        Err(refusal) => return *refusal,
    };
    let Some(token) = logout_token(&bytes) else {
        return body::bad_request("the body is not the one field logout_token");
    };
    // The one reading of the clock: the rules, the replay set and the store all judge at this instant.
    let now_ms = out.svc.now_ms();
    let now = now_ms / 1000;
    let client = &out.svc.client;
    let Ok(keys) = client.keys_for_token(&token).await else {
        return body::unavailable();
    };
    let settings = client.settings();
    let Ok(rules) = LogoutRules::new(&settings.issuer, &settings.client_id, now) else {
        return body::unavailable();
    };
    let verified = match verify_logout_token(&token, &keys, &rules) {
        Ok(verified) => verified,
        Err(error) => return refused(&out, error.code()).await,
    };
    let taken = out
        .replay
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner())
        .accept(verified, now);
    match taken {
        Ok(logout) => match end(&out, &logout, now_ms).await {
            Ok(n) => {
                note(&out, if n > 0 { "ended" } else { "no_session" }).await;
                ok()
            }
            Err(()) => {
                let mut replay = out.replay.lock().unwrap_or_else(|p| p.into_inner());
                replay.forget(&logout);
                body::unavailable()
            }
        },
        Err(refusal) => match refusal.error() {
            ReplayError::Replayed => {
                note_bounded(&out, "replayed").await;
                ok()
            }
            ReplayError::Full => match refusal.into_unrecorded() {
                Some(logout) => match end(&out, &logout, now_ms).await {
                    Ok(_) => {
                        note_bounded(&out, "ended_replay_set_full").await;
                        ok()
                    }
                    Err(()) => body::unavailable(),
                },
                None => body::unavailable(),
            },
            other => refused(&out, other.code()).await,
        },
    }
}

/// The token of a body that is exactly one field `logout_token`, in ASCII and not empty: a JWT is base64url and dots,
/// so a byte outside ASCII is no token, and the decoder's rewriting of one (to U+FFFD) is not allowed to make it look
/// like one.
fn logout_token(bytes: &[u8]) -> Option<String> {
    if !bytes.is_ascii() {
        return None;
    }
    let fields: Vec<(String, String)> = serde_urlencoded::from_bytes(bytes).ok()?;
    match fields.as_slice() {
        [(name, token)] if name == "logout_token" && !token.is_empty() => Some(token.clone()),
        _ => None,
    }
}

/// Ends the sessions the logout names, in the store and then in the authenticator, and says how many. `Err` when the
/// store could not.
async fn end<S: IdentityStore + Send + 'static>(
    out: &Out<S>,
    logout: &AcceptedLogout,
    now_ms: u64,
) -> Result<usize, ()> {
    let issuer = out.svc.client.settings().issuer.clone();
    let (sub, sid) = (
        logout.subject().map(str::to_owned),
        logout.sid().map(str::to_owned),
    );
    let ended = out
        .svc
        .with_store(move |s| s.end_for_logout(&issuer, sub.as_deref(), sid.as_deref(), now_ms))
        .await
        .map_err(|_| {
            eprintln!("meldframe-http-oidc: a back-channel logout could not end sessions")
        })?;
    for name in &ended {
        out.svc.auth.revoke(&name.session_ref());
    }
    Ok(ended.len())
}

/// A `back_channel_end` row with `code`. A delivery that ended sessions is the provider's own act, and a row for each
/// is as many as the provider sends.
async fn note<S: IdentityStore + Send + 'static>(out: &Out<S>, code: &str) {
    out.svc
        .record(NewEvent::new(EventKind::BackChannelEnd, code))
        .await;
}

/// Like [`note`], for what a caller can repeat without the provider: a replay of a genuine token, which stays good for
/// minutes, or a refused one. Written only within the hourly bound of the routes, so a loop cannot fill the log.
async fn note_bounded<S: IdentityStore + Send + 'static>(out: &Out<S>, code: &str) {
    if out.refused_window.check("refused").is_ok() {
        note(out, code).await;
    }
}

/// A token that failed a rule: a bounded row naming the rule, and a `400`.
async fn refused<S: IdentityStore + Send + 'static>(out: &Out<S>, code: &str) -> Response {
    note_bounded(out, &format!("refused_{code}")).await;
    reply::error(
        StatusCode::BAD_REQUEST,
        "invalid_logout_token",
        "the logout token was not accepted",
        false,
    )
}

/// `200` with no body: the provider needs nothing else.
fn ok() -> Response {
    Response::new(Body::empty())
}
