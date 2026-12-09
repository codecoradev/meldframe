//! The routes where a person answers the approvals of their agents (ADR-0022, slice 17).
//!
//! An agent that sends a delete of a frame is asked about first: the call is refused as `approval_required`, and an
//! approval waits for a person (E2.4, `meldframe_host::approvals`). Until this crate nobody could answer it. Two routes, for a
//! person with a session cookie and for nobody else:
//!
//! - `GET /v1/approvals`: the approvals of the person's workspace that wait, oldest first, at most 100, each
//!   `{id, actor, file, kind, nodeId, state, createdAt, expiresAt}`, never a command, a name or a text. The answer is
//!   `{"approvals": [...], "total": n}`.
//! - `POST /v1/approvals/{id}/decision` with `{"decision": "approve" | "deny"}` (at most 64 bytes, `application/json`,
//!   nothing else in it): `approve` lets the agent's same call through once, `deny` keeps it refused. The answer is
//!   `{"approval": {"id", "state"}}`. There is no "always": an approval covers one call (U7).
//!
//! A request with an `Authorization` header, whoever it is for, is `403 person_required`; a cookie must come from the page
//! of the server (`origin_not_allowed`); an approval of another workspace is `404 approval_not_found`, as one that never
//! existed; a second answer is `409 approval_not_pending`. The per-address and per-principal budgets, the slot and the time
//! limit are those of every route (`meldframe_http::Shared`). The codes are in `docs/error-codes.md`.
//!
//! What keeps the approvals is the server, behind the small [`Approver`] seam, and both calls a person makes take a
//! `PersonRef`, so the signature says who may answer (`tests/compile_fail.rs`). Nothing here is wired into the server
//! binary: slice 13a mounts [`routes`] with the same `Shared` as the other routes, and hands the sign-in cookie
//! authenticator to it.

mod approver;
mod fail;
mod routes;
mod wire;

pub use approver::Approver;
pub use routes::{DECISION_PATH, LIST_PATH, routes};
