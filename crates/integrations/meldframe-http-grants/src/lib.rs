//! The routes where a person decides which agents act for them (ADR-0022, slice 16a).
//!
//! - `GET /v1/grants`: the person's grants in the workspace of their credential, live ones first.
//! - `POST /v1/grants/{id}/approve` with an optional `{"cap": ["read", "change", "delete"]}`: a pending grant becomes
//!   active. Read only unless the person picks more, and never more than the person may do themselves.
//! - `POST /v1/grants/{id}/deny`: a pending grant is revoked, no call is owed to the identity provider, and the pair stays
//!   denied until the person allows the client again.
//! - `DELETE /v1/grants/{id}`: an active grant is revoked. `204`.
//! - `POST /v1/grants/{id}/allow-again` with an optional cap: a revoked client is let in again with a new grant. It also
//!   cancels the calls to the identity provider still owed for the client (a late one would revoke the refresh tokens of
//!   the new grant).
//! - `POST /v1/grants/{id}/retry-revoke` (no body): the person forces another call to the identity provider for a revoked
//!   grant whose calls failed or are still queued (slice 16b). A confirmed, cancelled or never owed call is
//!   `409 revoke_not_retryable`.
//!
//! **They are a person's routes.** The credential is the sign-in cookie (a request that is not a `GET` must come from the
//! page of the server, `403 origin_not_allowed` otherwise), or any credential `Authenticator` accepts, and then the kind
//! decides: an agent's bearer token, a good one included, is `403 person_required`. The person and the workspace come from
//! the credential, never from the request; a grant of another person or workspace is `404 grant_not_found`, the same as no
//! grant. They run under the transport's per-address and per-principal budgets and the call's slot and time limit, and
//! an id that is not the shape of a grant is refused before the table is asked. A body is at most 256 bytes.
//!
//! **A decision is the table first.** The grant table is read on every call of an agent (no JWT can be revoked at the
//! provider before it expires, so the table is the revocation): once it says a grant is revoked, the next call of any token
//! of it is `403 grant_revoked`. What follows is the index of the grants the agent's sockets are bound to
//! ([`meldframe_auth::LiveGrants`], which the bearer resolver fills): the grant leaves it and its reference goes on the
//! revocation bus, and every open `/v1/ws` and `/v1/live` socket opened with the grant's tokens closes with 4401 and
//! `session_ended`. The host's callbacks ([`OnEnded`] and [`Audit`]) deny the approvals the agent still has open and write
//! the auth log. The revoke at the identity provider is not made here either: the table queues it (`idp_revoke`), the
//! `RevokeWorker` of `meldframe-http-oidc` makes the call, and [`Grants::on_revoke_queued`] is how it is woken.
//!
//! The router is [`router`]; the host builds one [`Grants`] over the table the bearer resolver and the cookie lookup share
//! and merges the router into the server's, over the same `Shared`.

mod fail;
mod hooks;
mod routes;
mod service;
mod wire;

pub use hooks::{Audit, Event, OnEnded, Wake};
pub use service::{Entropy, Grants};

use axum::Router;
use axum::routing::{delete, get, post};
use meldframe_http::Shared;
use meldframe_identity::IdentityStore;
use routes::Routed;
use std::sync::Arc;

/// The routes of the grants over `shared` (the state of the server's router, so one set of budgets and one authenticator
/// cover them) and `grants`.
pub fn router<S: IdentityStore + Send + 'static>(
    shared: Arc<Shared>,
    grants: Arc<Grants<S>>,
) -> Router {
    Router::new()
        .route("/v1/grants", get(routes::list::<S>))
        .route("/v1/grants/{id}", delete(routes::revoke::<S>))
        .route("/v1/grants/{id}/approve", post(routes::approve::<S>))
        .route("/v1/grants/{id}/deny", post(routes::deny::<S>))
        .route(
            "/v1/grants/{id}/retry-revoke",
            post(routes::retry_revoke::<S>),
        )
        .route(
            "/v1/grants/{id}/allow-again",
            post(routes::allow_again::<S>),
        )
        .with_state(Arc::new(Routed { shared, grants }))
}
