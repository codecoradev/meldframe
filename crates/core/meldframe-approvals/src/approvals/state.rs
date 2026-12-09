//! The value types of an approval: where it is, the owner's verdict, the approval itself and an entry of the decision log.

use meldframe_rooms::ActivityKind;

/// Where an approval is. `Consumed` is the end of an approved one: it let one admission through.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ApprovalState {
    Pending,
    Approved,
    Denied,
    Expired,
    Consumed,
}

impl ApprovalState {
    /// The stable word of the state (`pending`, `approved`, `denied`, `expired`, `consumed`), as the routes write it.
    pub fn as_str(self) -> &'static str {
        match self {
            ApprovalState::Pending => "pending",
            ApprovalState::Approved => "approved",
            ApprovalState::Denied => "denied",
            ApprovalState::Expired => "expired",
            ApprovalState::Consumed => "consumed",
        }
    }
}

/// The owner's answer.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Verdict {
    Approve,
    Deny,
}

/// One approval: the op it covers (workspace, actor, file, and a fingerprint of the whole op: key, command, `if_seq` and dependencies) and where it is.
#[derive(Debug, Clone, PartialEq, Eq)]
#[non_exhaustive]
pub struct Approval {
    pub id: String,
    pub workspace: String,
    pub actor: String,
    pub file: String,
    pub key: String,
    /// The command summary: its kind and the node it is about.
    pub kind: ActivityKind,
    pub node_id: String,
    pub state: ApprovalState,
    pub created_at: u64,
    /// The approval is dead from this clock value on, whether it is pending or approved.
    pub expires_at: u64,
    pub(super) command: String,
}

/// One entry of the decision log: an approval turned Approved, Denied or Expired.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Decision {
    pub approval: String,
    pub actor: String,
    pub file: String,
    pub key: String,
    pub kind: ActivityKind,
    pub node_id: String,
    /// Approved, Denied or Expired.
    pub state: ApprovalState,
    /// Who decided; `None` for an expiry and for the server's own denial when a grant ended ([`Approvals::deny_open_of`]).
    pub by: Option<String>,
    pub at: u64,
}
