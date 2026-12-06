//! What the host plugs in beside the grant table: the auth log and the approvals of an agent whose grant ended. Both are
//! plain callbacks, so this crate depends on neither the Postgres adapter nor the server's approvals.

use meldframe_identity::{Grant, GrantId, PersonId, WorkspaceId};
use std::sync::Arc;

/// One decision of a person about a grant, for the auth log (`auth_events`). It holds ids and fixed words only: no
/// label, no client id, no subject.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Event {
    /// The kind of the event, in the words of the log's column: `grant_approved`, `grant_revoked`,
    /// `grant_allowed_again` or `idp_revoke`.
    pub kind: &'static str,
    /// The code that says which: `approved`, `denied`, `revoked`, `allowed_again` or
    /// `retry_requested`.
    pub code: &'static str,
    /// The person who decided.
    pub person: PersonId,
    /// The workspace of the grant.
    pub workspace: WorkspaceId,
    /// The grant the decision was about (for an Allow again, the new grant).
    pub grant: GrantId,
    /// When, in milliseconds since the Unix epoch.
    pub at_ms: u64,
}

/// Told of each decision once it is in the table. A log that cannot be written is the host's to retry or to lose: the
/// decision is already made, and a failure here changes nothing the person was told.
pub type Audit = Arc<dyn Fn(&Event) + Send + Sync>;

/// Told when a call to the identity provider has just been queued (a revoke, or a retry the person asked for), so that the
/// worker that makes the calls passes now and not at its next tick. A function and not a worker: this crate does not
/// know the worker, and the host hands it `RevokeWorker::waker`. It must not block.
pub type Wake = Arc<dyn Fn() + Send + Sync>;

/// Called for a grant that a decision just ended (a denied or a revoked grant), after the table says so, on the blocking
/// pool: the host denies the approvals its agent (`agent:<grant id>`) still has open in the grant's workspace. It may be
/// called twice for one grant when two requests race, so it must be safe to repeat.
pub type OnEnded = Arc<dyn Fn(&Grant) + Send + Sync>;
