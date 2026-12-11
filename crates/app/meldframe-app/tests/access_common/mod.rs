//! Shared helpers of the access tests (ADR-0022, slice 18): the answers a server gives, written as the shell hands them over.
#![allow(dead_code)]

use crate::common::Loopback;
use meldframe_app::{
    AccessAnswer, AccessOp, AccessRequest, AccessScreen, Action, ApprovalDecision, Effect, Event,
    GrantAction, GrantRow, Tier, Wire,
};
use meldframe_protocol::SessionInfo;
use serde_json::{Value, json};

pub const T: u64 = 1_700_000_000_000;
pub const MIN: u64 = 60_000;
pub const PERSON: &str = "per_aaaaaaaaaaaaaaaaaaaa";
pub const WORKSPACE: &str = "ws_aaaaaaaaaaaaaaaaaaaa";

/// The id of the `n`th grant (`n` below 26).
pub fn gid(n: u8) -> String {
    format!("gr_{}{}", "a".repeat(19), char::from(b'a' + n))
}

/// The id of the `n`th approval.
pub fn aid(n: u64) -> String {
    format!("apr_{n:032x}")
}

pub fn op(l: &mut Loopback, op: AccessOp) -> Vec<Effect> {
    l.send(Action::Access { op })
}

pub fn wire(l: &mut Loopback, answer: AccessAnswer) -> Vec<Effect> {
    l.send(Action::Wire {
        wire: Wire::Access { answer },
    })
}

pub fn state(l: &Loopback) -> Value {
    serde_json::to_value(&l.app.state().access).unwrap()
}

/// The requests among the effects, as JSON.
pub fn requests(fx: &[Effect]) -> Vec<Value> {
    fx.iter()
        .filter_map(|e| match e {
            Effect::Access { request } => Some(serde_json::to_value(request).unwrap()),
            _ => None,
        })
        .collect()
}

/// Whether the effects hold exactly this request, once.
pub fn asks(fx: &[Effect], request: AccessRequest) -> bool {
    let want = serde_json::to_value(request).unwrap();
    requests(fx).iter().filter(|r| **r == want).count() == 1
}

/// The body of `GET /v1/session`, made by the real type of the route (`SessionInfo`): a workspace, an actor, the tiers.
pub fn session_body() -> String {
    session_of(PERSON, WORKSPACE)
}

pub fn session_of(person: &str, workspace: &str) -> String {
    serde_json::to_string(&SessionInfo {
        workspace: workspace.into(),
        actor: format!("person:{person}"),
        tiers: vec!["read".into(), "change".into(), "delete".into()],
    })
    .unwrap()
}

/// The person is signed in.
pub fn sign_in(l: &mut Loopback) {
    wire(
        l,
        AccessAnswer::Session {
            status: 200,
            body: session_body(),
            now_ms: 0,
        },
    );
}

pub fn open_screen(l: &mut Loopback, screen: AccessScreen) -> Vec<Effect> {
    op(l, AccessOp::Show { screen })
}

/// A row of the list route, with every member `meldframe-http-grants` writes (`wire.rs`, `view`): times in milliseconds,
/// null where they do not apply.
pub fn grant(n: u8, state: &str, cap: &[&str], created: u64) -> Value {
    json!({"id": gid(n), "actor": format!("agent:{}", gid(n)), "label": format!("Client {n}"), "state": state,
           "cap": cap, "createdAt": created, "lastUsedAt": null, "revokedAt": null, "revokeReason": null,
           "idpRevoke": "none", "confirmedAt": null, "idpAttempts": 0, "idpNextAttemptAt": null})
}

pub fn grants_answer(l: &mut Loopback, rows: Vec<Value>) -> Vec<Effect> {
    wire(
        l,
        AccessAnswer::Grants {
            status: 200,
            body: json!({"grants": rows, "total": rows.len()}).to_string(),
        },
    )
}

/// The grants screen open and answered with `rows`.
pub fn agents_with(l: &mut Loopback, rows: Vec<Value>) {
    sign_in(l);
    open_screen(l, AccessScreen::Agents);
    grants_answer(l, rows);
}

pub fn agent(l: &Loopback, n: u8) -> GrantRow {
    let id = gid(n);
    let rows = &l.app.state().access.agents.rows;
    rows.iter()
        .find(|r| r.id == id)
        .unwrap_or_else(|| panic!("no row {id}"))
        .clone()
}

/// A row of the approvals route.
pub fn approval(n: u64, created: u64, expires: u64) -> Value {
    json!({"id": aid(n), "actor": "agent:gr_aaaaaaaaaaaaaaaaaaab", "file": "file_dev", "kind": "remove_node",
           "nodeId": format!("n{n}"), "state": "pending", "createdAt": created, "expiresAt": expires})
}

pub fn approvals_answer(l: &mut Loopback, now_ms: u64, rows: Vec<Value>) -> Vec<Effect> {
    wire(
        l,
        AccessAnswer::Approvals {
            now_ms,
            status: 200,
            body: json!({"approvals": rows, "total": rows.len()}).to_string(),
        },
    )
}

/// The approvals panel open and answered with `rows`, at time `T`.
pub fn approvals_with(l: &mut Loopback, rows: Vec<Value>) {
    sign_in(l);
    op(l, AccessOp::Tick { now_ms: T });
    open_screen(l, AccessScreen::Approvals);
    approvals_answer(l, T, rows);
}

pub fn approval_ids(l: &Loopback) -> Vec<String> {
    let rows = &l.app.state().access.approvals.rows;
    rows.iter().map(|r| r.id.clone()).collect()
}

pub fn decide(l: &mut Loopback, n: u64, decision: ApprovalDecision) -> Vec<Effect> {
    op(
        l,
        AccessOp::Decide {
            id: aid(n),
            decision,
        },
    )
}

pub fn press(l: &mut Loopback, n: u8, action: GrantAction) -> Vec<Effect> {
    op(l, AccessOp::Grant { id: gid(n), action })
}

pub fn pick(l: &mut Loopback, n: u8, tier: Tier, on: bool) -> Vec<Effect> {
    op(
        l,
        AccessOp::PickTier {
            id: gid(n),
            tier,
            on,
        },
    )
}

/// The codes of the refusals among the events a step raised.
pub fn refusals(l: &mut Loopback) -> Vec<String> {
    crate::common::refused(l)
}

/// Whether the events seen so far hold an access change (and forget them).
pub fn changed(l: &mut Loopback) -> bool {
    let had = l
        .events
        .iter()
        .any(|e| matches!(e, Event::AccessChanged {}));
    l.events.clear();
    had
}
