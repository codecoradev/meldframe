//! What the server sends, as the JSON of its routes (`meldframe-http-grants`, `meldframe-http-approvals`, `GET /v1/session`), handed to the
//! app layer as the shell hands it: the app layer reads it, so a field the reader drops or renames stops the test.

use super::{Rt, answer, op};
use meldframe_app::{AccessAnswer, AccessOp, AccessScreen, Action, ApprovalDecision, GrantAction};
use serde_json::{Value, json};

pub const T: u64 = 1_700_000_000_000;
pub const MIN: u64 = 60_000;
pub const PERSON: &str = "per_aaaaaaaaaaaaaaaaaaaa";
pub const WORKSPACE: &str = "ws_aaaaaaaaaaaaaaaaaaaa";
pub const LIFE: u64 = 15 * MIN;

/// The id of the `n`th grant (`n` below 26).
pub fn gid(n: u8) -> String {
    format!("gr_{}{}", "a".repeat(19), char::from(b'a' + n))
}

/// The id of the `n`th approval.
pub fn aid(n: u64) -> String {
    format!("apr_{n:032x}")
}

/// A row of the list route, with every member the route writes: times in milliseconds, null where they do not apply.
pub fn grant(n: u8, label: &str, state: &str, cap: &[&str], created: u64) -> Value {
    json!({"id": gid(n), "actor": format!("agent:{}", gid(n)), "label": label, "state": state,
           "cap": cap, "createdAt": created, "lastUsedAt": null, "revokedAt": null, "revokeReason": null,
           "idpRevoke": "none", "confirmedAt": null, "idpAttempts": 0, "idpNextAttemptAt": null})
}

/// A grant that was revoked: the reason and where the revoke at the identity provider stands.
pub fn ended(mut g: Value, reason: &str, idp: &str, at: u64) -> Value {
    g["state"] = json!("revoked");
    g["revokedAt"] = json!(at);
    g["revokeReason"] = json!(reason);
    g["idpRevoke"] = json!(idp);
    g
}

/// A row of the approvals route.
pub fn approval(n: u64, actor: &str, file: &str, created: u64, expires: u64) -> Value {
    json!({"id": aid(n), "actor": actor, "file": file, "kind": "remove_node",
           "nodeId": format!("n{n}"), "state": "pending", "createdAt": created, "expiresAt": expires})
}

/// A person is signed in: the answer of `GET /v1/session`.
pub fn sign_in_as(rt: &mut Rt, actor: &str) {
    answer(
        rt,
        AccessAnswer::Session {
            now_ms: 0,
            status: 200,
            body: json!({"workspace": WORKSPACE, "actor": actor, "tiers": ["read", "change", "delete"]})
                .to_string(),
        },
    );
}

pub fn sign_in(rt: &mut Rt) {
    sign_in_as(rt, &format!("person:{PERSON}"));
}

/// The server could not say who is signed in.
pub fn session_down(rt: &mut Rt) {
    answer(
        rt,
        AccessAnswer::Session {
            now_ms: 0,
            status: 503,
            body: json!({"error": {"code": "unavailable", "message": "x", "retryable": true}})
                .to_string(),
        },
    );
}

/// Nobody is signed in.
pub fn signed_out(rt: &mut Rt) {
    answer(
        rt,
        AccessAnswer::Session {
            now_ms: 0,
            status: 401,
            body: json!({"error": {"code": "unauthenticated", "message": "x", "retryable": false}})
                .to_string(),
        },
    );
}

pub fn show(rt: &mut Rt, screen: AccessScreen) {
    op(rt, AccessOp::Show { screen });
}

pub fn grants_answer(rt: &mut Rt, rows: Vec<Value>) {
    answer(
        rt,
        AccessAnswer::Grants {
            status: 200,
            body: json!({"grants": rows, "total": rows.len()}).to_string(),
        },
    );
}

/// Signed in, the Connected agents screen open and answered with `rows`.
pub fn agents_with(rt: &mut Rt, rows: Vec<Value>) {
    sign_in(rt);
    show(rt, AccessScreen::Agents);
    grants_answer(rt, rows);
}

pub fn approvals_answer(rt: &mut Rt, rows: Vec<Value>) {
    answer(
        rt,
        AccessAnswer::Approvals {
            now_ms: T,
            status: 200,
            body: json!({"approvals": rows, "total": rows.len()}).to_string(),
        },
    );
}

/// Signed in at time `T`, the Approvals screen open and answered with `rows`.
pub fn approvals_with(rt: &mut Rt, rows: Vec<Value>) {
    sign_in(rt);
    op(rt, AccessOp::Tick { now_ms: T });
    show(rt, AccessScreen::Approvals);
    approvals_answer(rt, rows);
}

/// The answer of a decision about a grant.
pub fn grant_done(rt: &mut Rt, n: u8, action: GrantAction, status: u16, code: Option<&str>) {
    let body = code.map_or_else(
        || "{}".to_owned(),
        |c| json!({"error": {"code": c, "message": "x", "retryable": false}}).to_string(),
    );
    answer(
        rt,
        AccessAnswer::Grant {
            id: gid(n),
            action,
            status,
            body,
        },
    );
}

/// The answer of a decision about an approval.
pub fn approval_done(
    rt: &mut Rt,
    n: u64,
    decision: ApprovalDecision,
    status: u16,
    code: Option<&str>,
) {
    let body = code.map_or_else(
        || "{}".to_owned(),
        |c| json!({"error": {"code": c, "message": "x", "retryable": false}}).to_string(),
    );
    answer(
        rt,
        AccessAnswer::Approval {
            id: aid(n),
            decision,
            status,
            body,
        },
    );
}

/// The Tick of the shell's clock.
pub fn tick(rt: &mut Rt, now_ms: u64) {
    super::tell(rt, Action::Tick { now_ms });
}
