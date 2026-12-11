//! What a front end asks of the access state to draw it, decided once here (rule U2): whether the signed-in person is a person (and not an
//! agent's credential), how many approvals and agents wait for an answer, whether a tier line can be switched, and whether a screen is
//! open. Each is written as the answers the shell hands over make the state, with no app around it.

#![cfg(feature = "access")]

// Under WASM these tests run through wasm-bindgen-test (`just wasm-test`), from the same source as the native run.
#[cfg(target_arch = "wasm32")]
use wasm_bindgen_test::wasm_bindgen_test as test;

use meldframe_app_access::{apply, view};
use meldframe_app_model::{
    AccessAnswer, AccessOp, AccessScreen, AccessState, GrantAction, SessionState,
};
use serde_json::json;

const WORKSPACE: &str = "ws_aaaaaaaaaaaaaaaaaaaa";
const T: u64 = 1_700_000_000_000;

fn answered(s: &mut AccessState, answer: AccessAnswer) {
    apply(s, AccessOp::Answered { answer }, &mut Vec::new());
}

fn signed_in_as(s: &mut AccessState, actor: &str) {
    answered(
        s,
        AccessAnswer::Session {
            status: 200,
            body: json!({"workspace": WORKSPACE, "actor": actor, "tiers": ["read"]}).to_string(),
            now_ms: 0,
        },
    );
}

fn grant(n: u8, state: &str) -> serde_json::Value {
    let id = format!("gr_{}{}", "a".repeat(19), char::from(b'a' + n));
    json!({"id": id, "actor": format!("agent:{id}"), "label": "Claude", "state": state, "cap": ["read"],
           "createdAt": T, "lastUsedAt": null, "revokedAt": null, "revokeReason": null, "idpRevoke": "none",
           "confirmedAt": null, "idpAttempts": 0, "idpNextAttemptAt": null})
}

fn grants(s: &mut AccessState, rows: Vec<serde_json::Value>) {
    answered(
        s,
        AccessAnswer::Grants {
            status: 200,
            body: json!({"grants": rows, "total": rows.len()}).to_string(),
        },
    );
}

#[test]
fn only_an_actor_that_starts_with_person_is_a_person() {
    let mut s = AccessState::default();
    assert!(!view::is_person(&s.session), "nobody asked yet");
    signed_in_as(&mut s, "person:per_aaaaaaaaaaaaaaaaaaaa");
    assert!(view::is_person(&s.session));
    // An agent's credential, asked of a page nobody is signed in on (a failed read does not sign out a person who is).
    let mut agent = AccessState::default();
    signed_in_as(&mut agent, "agent:dev");
    assert!(
        !view::is_person(&agent.session),
        "a development token is an agent: {:?}",
        agent.session
    );
    answered(
        &mut s,
        AccessAnswer::Session {
            status: 401,
            body: String::new(),
            now_ms: 0,
        },
    );
    assert!(matches!(s.session, SessionState::SignedOut {}));
    assert!(!view::is_person(&s.session));
}

#[test]
fn the_agents_that_wait_are_the_pending_rows_and_nothing_else() {
    let mut s = AccessState::default();
    assert_eq!(view::agents_asking(&s), 0);
    signed_in_as(&mut s, "person:per_aaaaaaaaaaaaaaaaaaaa");
    grants(
        &mut s,
        vec![
            grant(1, "pending"),
            grant(2, "pending"),
            grant(3, "active"),
            grant(4, "revoked"),
        ],
    );
    assert_eq!(view::agents_asking(&s), 2);
}

#[test]
fn the_approvals_that_wait_are_the_rows_the_app_shows() {
    let mut s = AccessState::default();
    assert_eq!(view::approvals_waiting(&s), 0);
    signed_in_as(&mut s, "person:per_aaaaaaaaaaaaaaaaaaaa");
    apply(&mut s, AccessOp::Tick { now_ms: T }, &mut Vec::new());
    let row = |n: u64, expires: u64| {
        json!({"id": format!("apr_{n:032x}"), "actor": "agent:x", "file": "f", "kind": "remove_node",
               "nodeId": "n1", "state": "pending", "createdAt": T - 1000, "expiresAt": expires})
    };
    answered(
        &mut s,
        AccessAnswer::Approvals {
            now_ms: T,
            status: 200,
            body: json!({"approvals": [row(1, T + 60_000), row(2, T - 1)], "total": 2}).to_string(),
        },
    );
    assert_eq!(
        view::approvals_waiting(&s),
        1,
        "the one past its time is not waiting"
    );
}

#[test]
fn a_tier_line_can_be_switched_only_while_it_is_not_locked_and_its_row_has_no_answer_out() {
    let mut s = AccessState::default();
    signed_in_as(&mut s, "person:per_aaaaaaaaaaaaaaaaaaaa");
    apply(
        &mut s,
        AccessOp::Show {
            screen: AccessScreen::Agents,
        },
        &mut Vec::new(),
    );
    grants(&mut s, vec![grant(1, "pending")]);
    let row = s.agents.rows[0].clone();
    let change = row.lines.iter().find(|l| !l.locked).expect("a free line");
    let read = row.lines.iter().find(|l| l.locked).expect("Read is locked");
    assert!(view::can_switch(&row, change));
    assert!(!view::can_switch(&row, read), "Read is always in");
    apply(
        &mut s,
        AccessOp::Grant {
            id: row.id.clone(),
            action: GrantAction::Approve,
        },
        &mut Vec::new(),
    );
    let busy = s.agents.rows[0].clone();
    assert!(busy.busy);
    assert!(
        !view::can_switch(&busy, change),
        "no switching while the answer is out"
    );
}

#[test]
fn a_screen_is_open_when_either_is() {
    let mut s = AccessState::default();
    assert!(!view::screen_open(&s));
    signed_in_as(&mut s, "person:per_aaaaaaaaaaaaaaaaaaaa");
    for screen in [AccessScreen::Agents, AccessScreen::Approvals] {
        let mut t = s.clone();
        apply(&mut t, AccessOp::Show { screen }, &mut Vec::new());
        assert!(view::screen_open(&t), "{screen:?}");
        apply(&mut t, AccessOp::Hide { screen }, &mut Vec::new());
        assert!(!view::screen_open(&t), "{screen:?} closed");
    }
}
