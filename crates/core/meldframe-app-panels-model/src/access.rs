//! The rows and the state of the access screens: the grants of the Connected agents screen and the approvals that wait for
//! the person (ADR-0022, slice 18).
//!
//! The vocabulary is `meldframe-app-access-model`; the rules are `meldframe-app-access`.

use crate::actor::ActorView;
use meldframe_app_access_model::vocab::{
    AccessClock, ApprovalDecision, GrantAction, GrantStatus, RevokeInfo, SessionState, Tier,
    TierLine,
};
use serde::{Deserialize, Serialize};
use ts_rs::TS;

/// A grant of the Connected agents screen. Every text is safe to show as it is (rule U9).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[ts(export)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct GrantRow {
    pub id: String,
    /// The agent's actor string, `agent:<id>`, as its lane in the Activity panel names it.
    pub actor: ActorView,
    pub label: String,
    pub status: GrantStatus,
    /// The tiers the server holds for the grant, as it said them (a cap that names no tier reads as Read only).
    pub cap: Vec<Tier>,
    /// The tiers Approve or Allow again would give: Read only until the person picks more (`AccessOp::PickTier`).
    pub chosen: Vec<Tier>,
    pub lines: Vec<TierLine>,
    #[ts(type = "number")]
    pub created_at_ms: u64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional, type = "number")]
    pub last_used_at_ms: Option<u64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional, type = "number")]
    pub revoked_at_ms: Option<u64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub revoke: Option<RevokeInfo>,
    pub can: Vec<GrantAction>,
    pub busy: bool,
}

/// The Connected agents screen.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize, TS)]
#[ts(export)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct AgentsState {
    pub open: bool,
    pub loading: bool,
    pub loaded: bool,
    /// The code of the last read or decision that failed; the rows stay as they were.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub error: Option<String>,
    /// Pending grants first, then active, then ended, the newest first in each.
    pub rows: Vec<GrantRow>,
}

/// An approval that is waiting for the person: never a command, a name or a text, only who asked, in which file, what
/// kind of change and the node. Every text is safe to show as it is (rule U9).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[ts(export)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct ApprovalRow {
    pub id: String,
    pub actor: ActorView,
    pub file: String,
    /// The kind of change, a stable snake_case word of the server (`remove_node`); the front end words it.
    pub kind: String,
    pub node_id: String,
    #[ts(type = "number")]
    pub created_at_ms: u64,
    /// The row goes at this time if nobody answers (15 minutes after the request).
    #[ts(type = "number")]
    pub expires_at_ms: u64,
    pub busy: bool,
    /// The two answers, `[approve, deny]`; none while one is out.
    pub can: Vec<ApprovalDecision>,
}

/// The approvals panel.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize, TS)]
#[ts(export)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct ApprovalsState {
    pub open: bool,
    pub loading: bool,
    pub loaded: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub error: Option<String>,
    /// The approvals to show: pending and not expired, the oldest first, at most 100.
    pub rows: Vec<ApprovalRow>,
}

/// Identity, grants and approvals (ADR-0022, slice 18): `AppState::access`.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize, TS)]
#[ts(export)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct AccessState {
    pub session: SessionState,
    pub agents: AgentsState,
    pub approvals: ApprovalsState,
    /// The app's own timers, not for a front end.
    #[serde(skip)]
    #[ts(skip)]
    pub clock: AccessClock,
}
