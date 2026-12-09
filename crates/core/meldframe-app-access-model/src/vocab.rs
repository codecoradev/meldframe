//! The vocabulary of the access screens: a tier, who is signed in, where a grant stands and the buttons of a row, and the
//! answer a person gives an approval (ADR-0022, slice 18).
//!
//! Data only.

use serde::{Deserialize, Serialize};
use ts_rs::TS;

/// A risk tier (glossary), spelled as the wire spells it: `read`, `change`, `delete`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize, TS)]
#[ts(export)]
#[serde(rename_all = "lowercase")]
pub enum Tier {
    Read,
    Change,
    Delete,
}

/// Who is signed in, as `GET /v1/session` says.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[ts(export)]
#[serde(
    tag = "state",
    rename_all = "camelCase",
    rename_all_fields = "camelCase",
    deny_unknown_fields
)]
pub enum SessionState {
    /// Nobody has asked yet.
    Unknown {},
    /// The server said there is no sign-in session (`401`, or a session that ended).
    SignedOut {},
    /// A person is signed in. The route sends ids and no names, so `name` and `workspace_name` are the ids (a fixed,
    /// safe shape, rule U9) until the server sends names; they are never empty.
    /// `actor` is the person's actor string, `person:<id>`, for telling the person's own changes.
    SignedIn {
        person_id: String,
        actor: String,
        name: String,
        workspace_id: String,
        workspace_name: String,
    },
    /// The server could not say (`unavailable`, or a route this server does not have): `code` is a short snake_case word.
    Unavailable { code: String },
}

impl Default for SessionState {
    fn default() -> Self {
        Self::Unknown {}
    }
}

/// Where a grant is: the words of the server.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, TS)]
#[ts(export)]
#[serde(rename_all = "camelCase")]
pub enum GrantStatus {
    Pending,
    Active,
    Revoked,
}

/// Why a grant ended, and where the revoke at the identity provider stands (the words of the server). `idp` decides
/// whether the Retry button shows.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, TS)]
#[ts(export)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct RevokeInfo {
    pub reason: RevokeReason,
    pub idp: IdpRevoke,
}

/// Why a grant was revoked.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, TS)]
#[ts(export)]
#[serde(rename_all = "camelCase")]
pub enum RevokeReason {
    Revoked,
    Denied,
    PersonDisabled,
}

/// Where the revoke at the identity provider stands.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, TS)]
#[ts(export)]
#[serde(rename_all = "camelCase")]
pub enum IdpRevoke {
    None,
    Queued,
    Confirmed,
    Failed,
    Cancelled,
}

/// A button of a row of the Connected agents screen.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, TS)]
#[ts(export)]
#[serde(rename_all = "camelCase")]
pub enum GrantAction {
    /// Make a pending grant active with the cap picked (`chosen`).
    Approve,
    /// Refuse a pending grant (the row stays, ended as denied).
    Deny,
    /// End an active grant.
    Revoke,
    /// Make a new active grant for a client that was ended, with the cap picked.
    AllowAgain,
    /// Ask the server to try the revoke at the identity provider again.
    RetryRevoke,
}

/// One of the three lines of a row: what a tier lets an agent do, in words the app layer holds (the server holds none),
/// and whether the cap in view has it. `locked` lines cannot be switched: Read always, and every line of a grant that
/// is not being chosen.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[ts(export)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct TierLine {
    pub tier: Tier,
    pub text: String,
    pub granted: bool,
    pub locked: bool,
}

/// The answer a person gives an approval: Approve once, or Deny. There is no "always" (U7).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, TS)]
#[ts(export)]
#[serde(rename_all = "camelCase")]
pub enum ApprovalDecision {
    Approve,
    Deny,
}

/// The timers of the access screens in `AccessState`: the last `now_ms` the app was given, and when the next read of an open
/// screen is due.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct AccessClock {
    pub now_ms: u64,
    pub poll_at_ms: Option<u64>,
}
