//! `GET /v1/session`: who the page is signed in as (ADR-0022, slice 11b).
//!
//! The route takes the session cookie and nothing else: an `Authorization` header is not read here, so a bearer token
//! is no way to learn a person's workspace and a cookie is not outranked by a header. The cookie is judged by the same
//! authenticator that the sockets and the other routes use, so a session that ended, went idle or reached its absolute
//! limit is a 401 here at once. A cookie that is no session is cleared; a store that cannot answer is a 503 and the
//! cookie stays. The answer is [`SessionInfo`]: workspace, actor and tiers, with no token, no cookie, no name and no
//! time. It is a `GET` that changes nothing (the idle timer aside, which any authenticated request restarts), so it
//! needs no `Origin` check; the answer is not readable cross-site because the server sends no CORS header.

use super::cookies;
use super::reply;
use super::service::Service;
use axum::body::Body;
use axum::http::Request;
use axum::response::Response;
use meldframe_auth::{AuthError, Authenticator, Credential};
use meldframe_identity::IdentityStore;
use meldframe_protocol::SessionInfo;
use std::sync::Arc;

/// The session route.
pub(crate) async fn session<S: IdentityStore + Send + 'static>(
    svc: Arc<Service<S>>,
    req: Request<Body>,
) -> Response {
    if let Err(refusal) = svc.gate(&svc.session_window, &req, "GET") {
        return *refusal;
    }
    let Some(cookie) = svc.session_cookie(req.headers()) else {
        return reply::unauthenticated(None);
    };
    match svc.auth.authenticate(Credential::cookie(cookie)).await {
        Ok(identity) => {
            let principal = identity.principal();
            // The authenticator of these routes makes persons only; a principal of another kind is not shown a
            // workspace by a route that is for the signed-in person.
            let Some(person) = principal.as_person() else {
                return reply::unauthenticated(None);
            };
            let info = SessionInfo {
                workspace: person.workspace().to_owned(),
                actor: person.actor().to_owned(),
                tiers: principal
                    .tiers()
                    .names()
                    .into_iter()
                    .map(str::to_owned)
                    .collect(),
            };
            match serde_json::to_string(&info) {
                Ok(body) => reply::json(body),
                Err(_) => reply::unavailable(),
            }
        }
        Err(AuthError::Unauthenticated) => {
            reply::unauthenticated(Some(cookies::session_clear(&svc.config.public_origin)))
        }
        Err(AuthError::Unavailable(_)) => reply::unavailable(),
        // A denial is the answer of the grant table to a bearer token; the authenticator of a cookie never gives one,
        // and if it did, this route would show the browser nothing and keep its cookie.
        Err(AuthError::Denied(_)) => reply::unauthenticated(None),
    }
}
