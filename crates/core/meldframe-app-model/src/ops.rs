//! What a person does on the access screens, what the shell is asked to send and what it hands back (ADR-0022, slice 18).
//!
//! The routes are the ADR's: `GET /v1/session`, `POST /v1/session/logout`, `GET /v1/grants` and its decisions, `GET /v1/approvals`
//! and `POST /v1/approvals/{id}/decision`. The request side (the path, the body) stays in the shell; the rules and the
//! reading of the answers are `meldframe-app-access`.

use crate::vocab::{ApprovalDecision, GrantAction, Tier};
use serde::{Deserialize, Serialize};
use ts_rs::TS;

/// A screen that reads from the server while it is open.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, TS)]
#[ts(export)]
#[serde(rename_all = "camelCase")]
pub enum AccessScreen {
    /// The Connected agents screen (`AppState::access.agents`).
    Agents,
    /// The approvals panel (`AppState::access.approvals`).
    Approvals,
}

/// A step of the access screens (`Action::Access`). Every one is refused as `not_signed_in` unless a person is signed in,
/// except `CheckSession`, `SignIn`, `Answered` and `Tick`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[ts(export)]
#[serde(
    tag = "type",
    rename_all = "camelCase",
    rename_all_fields = "camelCase",
    deny_unknown_fields
)]
pub enum AccessOp {
    /// Ask who is signed in (`AccessRequest::FetchSession`). The shell sends it when the page starts.
    CheckSession {},
    /// Begin signing in (`AccessRequest::SignIn`); the shell leaves for the provider's page.
    SignIn {},
    /// End this sign-in session, or every one of the person with `all` (`AccessRequest::SignOut`).
    SignOut { all: bool },
    /// Open a screen and read what it shows; it is read again every 5 seconds while it stays open.
    Show { screen: AccessScreen },
    /// Close a screen.
    Hide { screen: AccessScreen },
    /// Read the open screens again now (the Retry button of a failed read).
    Retry {},
    /// Switch a tier on or off in the cap picked for a pending or ended grant. Read cannot be switched off.
    PickTier { id: String, tier: Tier, on: bool },
    /// Press a button of a row of the Connected agents screen (the row's `can` lists them).
    Grant { id: String, action: GrantAction },
    /// Answer an approval: Approve once, or Deny.
    Decide {
        id: String,
        decision: ApprovalDecision,
    },
    /// A change was refused as `approval_required`: read the approvals once, whether the panel is open or not. The app sends
    /// it itself.
    ApprovalRequired {},
    /// The shell's clock: expired approvals go, and an open screen is read when it is due. The app takes it from
    /// `Action::Tick`.
    Tick {
        #[ts(type = "number")]
        now_ms: u64,
    },
    /// The answer of a request (what `Wire::Access` stands for).
    Answered { answer: AccessAnswer },
}

/// A request the shell sends for the app. Whatever the answer is, the shell reports it as `Wire::Access`; a request that got
/// no answer at all (the network, a timeout) is reported with `status` 0.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[ts(export)]
#[serde(
    tag = "type",
    rename_all = "camelCase",
    rename_all_fields = "camelCase",
    deny_unknown_fields
)]
pub enum AccessRequest {
    /// `GET /v1/session`. Answered as `AccessAnswer::Session`.
    FetchSession {},
    /// Leave for `GET /v1/auth/login` (the shell adds `return_to`). Nothing comes back.
    SignIn {},
    /// `POST /v1/session/logout` with `{"all": all}`. Answered as `AccessAnswer::SignOut`.
    SignOut { all: bool },
    /// `GET /v1/grants`. Answered as `AccessAnswer::Grants`.
    FetchGrants {},
    /// A decision about a grant: `approve` is `POST /v1/grants/{id}/approve` and `allowAgain` is `POST .../allow-again`, both
    /// with `cap` (the tiers picked, Read always among them); `deny` is `POST .../deny`, `revoke` is `DELETE /v1/grants/{id}` and
    /// `retryRevoke` is `POST .../retry-revoke`, which carry no cap. Answered as `AccessAnswer::Grant`.
    Grant {
        id: String,
        action: GrantAction,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        #[ts(optional)]
        cap: Option<Vec<Tier>>,
    },
    /// `GET /v1/approvals`. Answered as `AccessAnswer::Approvals`.
    FetchApprovals {},
    /// `POST /v1/approvals/{id}/decision` with `{"decision": "approve" | "deny"}`. Answered as `AccessAnswer::Approval`.
    Decide {
        id: String,
        decision: ApprovalDecision,
    },
}

/// The raw answer of a request: the status and the text as the network gave them, nothing parsed (`Wire::Access`). The app
/// layer reads and checks them; a body that is not the server's is the failure of its request with the code `unavailable`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[ts(export)]
#[serde(
    tag = "route",
    rename_all = "camelCase",
    rename_all_fields = "camelCase",
    deny_unknown_fields
)]
pub enum AccessAnswer {
    /// A session answer stamped when the request started, to schedule the next access read.
    Session {
        status: u16,
        body: String,
        #[serde(default)]
        #[ts(type = "number")]
        now_ms: u64,
    },
    SignOut {
        status: u16,
        body: String,
    },
    Grants {
        status: u16,
        body: String,
    },
    /// The answer of `AccessRequest::Grant` with this `id` and `action`.
    Grant {
        id: String,
        action: GrantAction,
        status: u16,
        body: String,
    },
    /// The answer of `AccessRequest::FetchApprovals`, with the shell's clock when it came.
    Approvals {
        #[ts(type = "number")]
        now_ms: u64,
        status: u16,
        body: String,
    },
    /// The answer of `AccessRequest::Decide` with this `id` and `decision`.
    Approval {
        id: String,
        decision: ApprovalDecision,
        status: u16,
        body: String,
    },
}
