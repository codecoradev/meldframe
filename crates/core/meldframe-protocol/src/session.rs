//! What `GET /v1/session` answers: who the page is signed in as (ADR-0022, slice 11b).
//!
//! The editor reads its actor and workspace from here instead of from its build. The shape holds nothing secret: no
//! cookie, no token, no e-mail address and no time (the page learns that a session ended from a 401).

use serde::{Deserialize, Serialize};
use ts_rs::TS;

/// The signed-in person of the cookie that asked: the workspace, the actor and the risk tiers the session may reach
/// (`read`, `change` and `delete`, in that order, for the ones it holds).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
#[ts(export)]
pub struct SessionInfo {
    pub workspace: String,
    pub actor: String,
    pub tiers: Vec<String>,
}
