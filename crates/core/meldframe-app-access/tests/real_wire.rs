//! The readers of `meldframe-app-access` against the bodies the real routes write. A reader that guesses a name the server
//! does not use fails here and nowhere else, because every other test builds its own bodies.
//!
//! The session body is made by the real type of the route (`SessionInfo`). The grants and the approvals are written by
//! integration crates that a core crate cannot depend on, so their bodies are copied literally, member for member, from
//! `view` in `crates/integrations/meldframe-http-grants/src/wire.rs` and in
//! `crates/integrations/meldframe-http-approvals/src/wire.rs` (times in milliseconds, `null` where a member does not
//! apply, `total` beside the list), and the error body from `docs/error-codes.md`. A change to either `view` is a change
//! to these literals.

#![cfg(feature = "access")]

// Under WASM these tests run through wasm-bindgen-test (`just wasm-test`), from the same source as the native run.
#[cfg(target_arch = "wasm32")]
use wasm_bindgen_test::wasm_bindgen_test as test;

use meldframe_app_access::apply;
use meldframe_app_model::{
    AccessAnswer, AccessOp, AccessScreen, AccessState, GrantAction, GrantStatus, IdpRevoke,
    RevokeReason, SessionState, Tier,
};
use meldframe_protocol::SessionInfo;

const PERSON: &str = "per_aaaaaaaaaaaaaaaaaaaa";
const WORKSPACE: &str = "ws_aaaaaaaaaaaaaaaaaaaa";
const T: u64 = 1_700_000_000_000;

fn run(s: &mut AccessState, op: AccessOp) {
    apply(s, op, &mut Vec::new());
}

fn answer(s: &mut AccessState, answer: AccessAnswer) {
    run(s, AccessOp::Answered { answer });
}

fn signed_in() -> AccessState {
    let mut s = AccessState::default();
    let body = serde_json::to_string(&SessionInfo {
        workspace: WORKSPACE.into(),
        actor: format!("person:{PERSON}"),
        tiers: ["read", "change", "delete"].map(String::from).to_vec(),
    })
    .unwrap();
    answer(
        &mut s,
        AccessAnswer::Session {
            status: 200,
            body,
            now_ms: 0,
        },
    );
    s
}

#[test]
fn the_session_body_of_the_route_signs_the_person_in() {
    let s = signed_in();
    assert_eq!(
        s.session,
        SessionState::SignedIn {
            person_id: PERSON.into(),
            actor: format!("person:{PERSON}"),
            name: PERSON.into(),
            workspace_id: WORKSPACE.into(),
            workspace_name: WORKSPACE.into()
        }
    );
    // the same body as the route writes it: three members, in the order of the type
    let mut s = AccessState::default();
    let body = format!(
        r#"{{"workspace":"{WORKSPACE}","actor":"person:{PERSON}","tiers":["read","change"]}}"#
    );
    answer(
        &mut s,
        AccessAnswer::Session {
            status: 200,
            body,
            now_ms: 0,
        },
    );
    assert!(matches!(s.session, SessionState::SignedIn { .. }));
}

#[test]
fn the_error_body_of_the_routes_gives_its_code() {
    // `{"error": {"code", "message", "retryable"}}`, and `state` on `approval_not_pending`
    for (body, code) in [
        (
            r#"{"error":{"code":"unauthenticated","message":"Sign in to continue.","retryable":false}}"#,
            "unauthenticated",
        ),
        (
            r#"{"error":{"code":"approval_not_pending","message":"That approval was already answered.","retryable":false,"state":"approved"}}"#,
            "approval_not_pending",
        ),
        (
            r#"{"error":{"code":"grant_wrong_state","message":"x","retryable":false}}"#,
            "grant_wrong_state",
        ),
    ] {
        assert_eq!(meldframe_app_access::error_code(body), code, "{body}");
    }
}

/// A pending grant, an active one that has been used, a revoked one whose revoke at the provider gave up, a denied one,
/// and one whose revoke waits: each as `view` writes it.
const GRANTS: &str = r#"{"grants":[
 {"id":"gr_aaaaaaaaaaaaaaaaaaab","actor":"agent:gr_aaaaaaaaaaaaaaaaaaab","label":"Claude","state":"pending",
  "cap":["read"],"createdAt":1700000000005,"lastUsedAt":null,"revokedAt":null,"revokeReason":null,
  "idpRevoke":"none","confirmedAt":null,"idpAttempts":0,"idpNextAttemptAt":null},
 {"id":"gr_aaaaaaaaaaaaaaaaaaac","actor":"agent:gr_aaaaaaaaaaaaaaaaaaac","label":"Cursor","state":"active",
  "cap":["read","change"],"createdAt":1700000000004,"lastUsedAt":1700000000900,"revokedAt":null,"revokeReason":null,
  "idpRevoke":"none","confirmedAt":null,"idpAttempts":0,"idpNextAttemptAt":null},
 {"id":"gr_aaaaaaaaaaaaaaaaaaad","actor":"agent:gr_aaaaaaaaaaaaaaaaaaad","label":"Old","state":"revoked",
  "cap":["read","change","delete"],"createdAt":1700000000003,"lastUsedAt":1700000000100,"revokedAt":1700000000200,
  "revokeReason":"revoked","idpRevoke":"failed","confirmedAt":null,"idpAttempts":16,"idpNextAttemptAt":null},
 {"id":"gr_aaaaaaaaaaaaaaaaaaae","actor":"agent:gr_aaaaaaaaaaaaaaaaaaae","label":"Nope","state":"revoked",
  "cap":["read"],"createdAt":1700000000002,"lastUsedAt":null,"revokedAt":1700000000300,"revokeReason":"denied",
  "idpRevoke":"none","confirmedAt":null,"idpAttempts":0,"idpNextAttemptAt":null},
 {"id":"gr_aaaaaaaaaaaaaaaaaaaf","actor":"agent:gr_aaaaaaaaaaaaaaaaaaaf","label":"Waiting","state":"revoked",
  "cap":["read"],"createdAt":1700000000001,"lastUsedAt":null,"revokedAt":1700000000400,"revokeReason":"person_disabled",
  "idpRevoke":"queued","confirmedAt":null,"idpAttempts":2,"idpNextAttemptAt":1700000030400}
],"total":5}"#;

#[test]
fn the_grants_body_of_the_route_reads_in_the_order_of_the_screen_with_its_times_and_words() {
    let mut s = signed_in();
    run(
        &mut s,
        AccessOp::Show {
            screen: AccessScreen::Agents,
        },
    );
    answer(
        &mut s,
        AccessAnswer::Grants {
            status: 200,
            body: GRANTS.into(),
        },
    );
    let rows = &s.agents.rows;
    let ids: Vec<&str> = rows.iter().map(|r| &r.id[r.id.len() - 1..]).collect();
    assert_eq!(
        ids,
        ["b", "c", "d", "e", "f"],
        "pending, active, then ended, newest first"
    );
    assert_eq!(rows[0].status, GrantStatus::Pending);
    assert_eq!(rows[0].label, "Claude");
    assert_eq!(rows[0].created_at_ms, T + 5);
    assert_eq!(rows[1].status, GrantStatus::Active);
    assert_eq!(rows[1].cap, vec![Tier::Read, Tier::Change]);
    assert_eq!(rows[1].last_used_at_ms, Some(T + 900));
    assert_eq!(rows[1].revoked_at_ms, None);
    assert_eq!(rows[2].cap, vec![Tier::Read, Tier::Change, Tier::Delete]);
    assert_eq!(rows[2].last_used_at_ms, Some(T + 100));
    assert_eq!(rows[2].revoked_at_ms, Some(T + 200));
    let revoke = rows[2].revoke.expect("an ended grant says why");
    assert_eq!(
        (revoke.reason, revoke.idp),
        (RevokeReason::Revoked, IdpRevoke::Failed)
    );
    // the revoke at the provider gave up: Retry is offered beside Allow again
    assert_eq!(
        rows[2].can,
        vec![GrantAction::AllowAgain, GrantAction::RetryRevoke]
    );
    let denied = rows[3].revoke.expect("denied");
    assert_eq!(
        (denied.reason, denied.idp),
        (RevokeReason::Denied, IdpRevoke::None)
    );
    assert_eq!(rows[3].can, vec![GrantAction::AllowAgain]);
    let queued = rows[4].revoke.expect("queued");
    assert_eq!(
        (queued.reason, queued.idp),
        (RevokeReason::PersonDisabled, IdpRevoke::Queued)
    );
    assert_eq!(rows[4].actor.actor, "agent:gr_aaaaaaaaaaaaaaaaaaaf");
}

/// An approval as `view` writes it, and one that has already been answered.
const APPROVALS: &str = r#"{"approvals":[
 {"id":"apr_00000000000000000000000000000002","actor":"agent:gr_aaaaaaaaaaaaaaaaaaab","file":"file_dev",
  "kind":"remove_node","nodeId":"n2","state":"pending","createdAt":1700000000002,"expiresAt":1700000900002},
 {"id":"apr_00000000000000000000000000000001","actor":"agent:gr_aaaaaaaaaaaaaaaaaaab","file":"file_dev",
  "kind":"remove_node","nodeId":"n1","state":"pending","createdAt":1700000000001,"expiresAt":1700000900001},
 {"id":"apr_00000000000000000000000000000003","actor":"agent:gr_aaaaaaaaaaaaaaaaaaab","file":"file_dev",
  "kind":"remove_node","nodeId":"n3","state":"approved","createdAt":1700000000003,"expiresAt":1700000900003}
],"total":3}"#;

#[test]
fn the_approvals_body_of_the_route_shows_the_pending_ones_oldest_first_until_they_expire() {
    let mut s = signed_in();
    run(
        &mut s,
        AccessOp::Show {
            screen: AccessScreen::Approvals,
        },
    );
    answer(
        &mut s,
        AccessAnswer::Approvals {
            now_ms: T + 10,
            status: 200,
            body: APPROVALS.into(),
        },
    );
    let rows = &s.approvals.rows;
    let nodes: Vec<&str> = rows.iter().map(|r| r.node_id.as_str()).collect();
    assert_eq!(nodes, ["n1", "n2"], "the answered one is not shown");
    assert_eq!(rows[0].file, "file_dev");
    assert_eq!(rows[0].kind, "remove_node");
    assert_eq!(rows[0].created_at_ms, T + 1);
    assert_eq!(rows[0].expires_at_ms, T + 900_001);
    assert_eq!(rows[0].actor.actor, "agent:gr_aaaaaaaaaaaaaaaaaaab");
}
