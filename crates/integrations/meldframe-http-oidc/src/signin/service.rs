//! What every handler of the sign-in routes shares: the settings, the client, the store, the log, the authenticator and
//! the rate limits, and the few steps that more than one handler takes (the store from an async handler, an event of
//! the log, the end of a session, the gate in front of a route).
//!
//! The store is synchronous and, for Postgres, bridges to its own runtime, so a handler never calls it on the thread
//! that serves the request: it goes through [`Service::with_store`], which runs the call on a blocking thread and holds
//! the lock for that one call. A failure of the store, of the thread or of the lock is the same answer to the person:
//! the store could not answer.

use super::config::SignInConfig;
use super::cookies;
use super::limits::Window;
use super::log::AuthLog;
use super::reply;
use axum::body::Body;
use axum::http::{HeaderMap, Method, Request, header};
use axum::response::Response;
use meldframe_auth::{SessionAuthenticator, origin_ok};
use meldframe_http::peer;
use meldframe_identity::{
    IdentityError, IdentitySessions, IdentityStore, PersonId, SessionName, WorkspaceId,
};
use meldframe_identity_pg::{EventKind, NewEvent};
use std::sync::{Arc, Mutex};

use crate::OidcClient;

/// The most a body of these routes may declare: they take none, and a client that sends one gets a 413.
const MAX_BODY: u64 = 1024;

/// The shared state of the routes. Cheap to share: the router holds one `Arc` of it.
pub(crate) struct Service<S> {
    pub config: SignInConfig,
    pub client: OidcClient,
    pub store: Arc<Mutex<S>>,
    pub log: Arc<dyn AuthLog>,
    pub auth: Arc<SessionAuthenticator<IdentitySessions<S>>>,
    pub login_window: Window,
    pub callback_window: Window,
    pub attempt_window: Window,
    pub session_window: Window,
}

impl<S: IdentityStore + Send + 'static> Service<S> {
    pub(crate) fn now_ms(&self) -> u64 {
        (self.config.wall_clock)()
    }

    /// The time in seconds, which the pure core and the client read.
    pub(crate) fn now_secs(&self) -> u64 {
        self.now_ms() / 1000
    }

    /// One call of the store, on a blocking thread, under the lock.
    pub(crate) async fn with_store<T, F>(&self, call: F) -> Result<T, IdentityError>
    where
        T: Send + 'static,
        F: FnOnce(&mut S) -> Result<T, IdentityError> + Send + 'static,
    {
        let store = self.store.clone();
        let done = tokio::task::spawn_blocking(move || {
            let mut store = store.lock().map_err(|_| IdentityError::Unavailable)?;
            call(&mut store)
        })
        .await;
        done.unwrap_or(Err(IdentityError::Unavailable))
    }

    /// Writes an event of the auth log. A log that cannot take it is not a reason to refuse a sign-in: the line on the
    /// standard error says that it happened and nothing of the event.
    pub(crate) async fn record(&self, event: Option<NewEvent>) {
        let Some(event) = event else { return };
        let log = self.log.clone();
        let now = self.now_ms();
        let done = tokio::task::spawn_blocking(move || log.record(&event, now)).await;
        if !matches!(done, Ok(Ok(_))) {
            eprintln!("meldframe-http-oidc: the auth log did not take an event");
        }
    }

    /// Ends the session whose cookie value a request carried, in the store and then in the authenticator, so that the
    /// next request and the open sockets of that session are refused, and writes a `sign_out` row with `code` when a
    /// live session ended. Nothing happens for no cookie. The session is read and ended under one lock, so the row
    /// names the person whose session it was. False when the store could not answer (a caller that must tell the person
    /// says so; the sign-in routes go on, as they always have).
    pub(crate) async fn end_session_of(&self, cookie: Option<&str>, code: &'static str) -> bool {
        let Some(cookie) = cookie else { return true };
        let name = SessionName::of(cookie);
        let (now, limits) = (self.now_ms(), self.config.limits);
        let held = name.clone();
        let done = self
            .with_store(move |s| {
                let seen = s.find_session(&held, now, &limits)?;
                Ok((seen, s.end_session(&held, now)?))
            })
            .await;
        match done {
            Ok((seen, ended)) => {
                self.auth.revoke(&name.session_ref());
                if let (true, Some(session)) = (ended, seen) {
                    self.record(sign_out(code, &session.person, &session.workspace))
                        .await;
                }
                true
            }
            Err(_) => {
                eprintln!("meldframe-http-oidc: a session could not be ended");
                false
            }
        }
    }

    /// The gate every route passes first: a `HEAD` is refused (405: axum would give a `GET` route a `HEAD` too, and a
    /// prefetch must not spend a login), a body is refused (413) and the rate limit of the address is spent (429).
    pub(crate) fn gate(
        &self,
        window: &Window,
        req: &Request<Body>,
        allow: &'static str,
    ) -> Result<(), Box<Response>> {
        if req.method() == Method::HEAD {
            return Err(Box::new(reply::method_not_allowed(allow)));
        }
        if declared_over(req.headers(), MAX_BODY) {
            return Err(Box::new(reply::too_large()));
        }
        window
            .check(&peer(req))
            .map_err(|wait| Box::new(reply::rate_limited(wait)))
    }

    /// Whether a request that changes state comes from the page of this server (ADR-0022, `Origin`).
    pub(crate) fn comes_from_our_page(&self, headers: &HeaderMap) -> bool {
        let origin = headers.get_all(header::ORIGIN).iter().map(|v| v.as_bytes());
        let site = headers
            .get_all("sec-fetch-site")
            .iter()
            .map(|v| v.as_bytes());
        origin_ok(&self.config.public_origin, origin, site)
    }

    /// The session cookie of a request, when it carries one.
    pub(crate) fn session_cookie<'h>(&self, headers: &'h HeaderMap) -> Option<&'h str> {
        cookies::read(headers, self.config.public_origin.session_cookie())
    }
}

/// A `sign_out` row for `person`, or nothing for a code that is not one of ours.
pub(crate) fn sign_out(code: &str, person: &PersonId, workspace: &WorkspaceId) -> Option<NewEvent> {
    NewEvent::new(EventKind::SignOut, code).map(|e| e.of_person(person).in_workspace(workspace))
}

/// A body is declared over `max` bytes by a `Content-Length` over it, one that does not parse, two of them, or a
/// `Transfer-Encoding` (a chunked body has no length to read). No length at all is an empty body.
pub(crate) fn declared_over(headers: &HeaderMap, max: u64) -> bool {
    if headers.contains_key(header::TRANSFER_ENCODING) {
        return true;
    }
    let mut lengths = headers.get_all(header::CONTENT_LENGTH).iter();
    let declared = match (lengths.next(), lengths.next()) {
        (None, _) => Some(0),
        (Some(one), None) => one.to_str().ok().and_then(|t| t.parse::<u64>().ok()),
        (Some(_), Some(_)) => None,
    };
    declared.is_none_or(|n| n > max)
}

#[cfg(test)]
mod tests {
    use super::*;
    use axum::http::HeaderValue;

    fn with(name: &'static str, values: &[&'static str]) -> HeaderMap {
        let mut headers = HeaderMap::new();
        for v in values {
            headers.append(name, HeaderValue::from_static(v));
        }
        headers
    }

    #[test]
    fn a_body_is_declared_by_a_long_odd_repeated_or_chunked_length() {
        let over = |headers: &HeaderMap| declared_over(headers, MAX_BODY);
        assert!(!over(&HeaderMap::new()));
        assert!(!over(&with("content-length", &["0"])));
        assert!(!over(&with("content-length", &["1024"])));
        for bad in [&["1025"][..], &["abc"], &["-1"], &["1", "1"], &[""]] {
            assert!(over(&with("content-length", bad)), "{bad:?}");
        }
        assert!(over(&with("transfer-encoding", &["chunked"])));
        assert!(!declared_over(&with("content-length", &["64"]), 64));
        assert!(declared_over(&with("content-length", &["65"]), 64));
    }
}
