//! The access screens across the JSON boundary (ADR-0022, slice 18): the actions, the raw answers (`Wire::Access`), the
//! effects and the state the web client sends and reads, through the plain-Rust `Bridge`. The rules are tested at the app
//! seam (`meldframe-app/tests/access_*.rs`); this file checks that the boundary carries them as the generated TypeScript
//! types say, and that a word outside the types is refused as an action and never reaches a rule.

use meldframe_wasm::Bridge;
use serde_json::{Value, json};

const T: u64 = 1_700_000_000_000;
const PERSON: &str = "per_aaaaaaaaaaaaaaaaaaaa";
const GRANT: &str = "gr_aaaaaaaaaaaaaaaaaaaa";
const APPROVAL: &str = "apr_00000000000000000000000000000001";

fn bridge() -> Bridge {
    let mut b = Bridge::new("person:x", "web", 7, "[]", 0, None).expect("the file loads");
    run(&mut b, json!({"type": "start", "nowMs": T}));
    run(&mut b, json!({"type": "connected", "nowMs": T + 1}));
    b
}

fn run(b: &mut Bridge, action: Value) -> Value {
    serde_json::from_str(&b.dispatch(&action.to_string()).expect("dispatch")).expect("json")
}

fn access(b: &mut Bridge, op: Value) -> Value {
    run(b, json!({"type": "access", "op": op}))
}

fn answer(b: &mut Bridge, answer: Value) -> Value {
    run(
        b,
        json!({"type": "wire", "wire": {"kind": "access", "answer": answer}}),
    )
}

fn state(b: &Bridge) -> Value {
    serde_json::from_str::<Value>(&b.state_json()).expect("json")["access"].clone()
}

fn events(b: &mut Bridge) -> Value {
    serde_json::from_str(&b.take_events_json()).expect("json")
}

fn requests(fx: &Value) -> Vec<Value> {
    let all = fx.as_array().unwrap();
    all.iter()
        .filter(|e| e["type"] == "access")
        .map(|e| e["request"].clone())
        .collect()
}

fn signed_in(b: &mut Bridge) {
    let who = json!({"workspace": "ws_aaaaaaaaaaaaaaaaaaaa", "actor": format!("person:{PERSON}"), "tiers": ["read", "change", "delete"]});
    answer(
        b,
        json!({"route": "session", "status": 200, "body": who.to_string(), "nowMs": 0}),
    );
}

#[test]
fn the_state_starts_unknown_and_a_check_asks_the_shell_for_the_session() {
    let mut b = bridge();
    assert_eq!(state(&b)["session"], json!({"state": "unknown"}));
    let fx = access(&mut b, json!({"type": "checkSession"}));
    assert_eq!(requests(&fx), vec![json!({"type": "fetchSession"})]);
    // the clock of the screens is not part of what a front end reads
    assert!(state(&b).get("clock").is_none());
}

#[test]
fn a_session_answer_without_a_clock_still_signs_in() {
    let mut b = bridge();
    let who = json!({"workspace": "ws_aaaaaaaaaaaaaaaaaaaa", "actor": format!("person:{PERSON}"), "tiers": ["read"]});
    answer(
        &mut b,
        json!({"route": "session", "status": 200, "body": who.to_string()}),
    );
    assert_eq!(state(&b)["session"]["state"], "signedIn");
}

#[test]
fn a_session_answer_signs_in_with_the_fields_in_camel_case_and_raises_the_event() {
    let mut b = bridge();
    events(&mut b);
    signed_in(&mut b);
    assert_eq!(
        state(&b)["session"],
        json!({"state": "signedIn", "personId": PERSON, "actor": format!("person:{PERSON}"), "name": PERSON,
               "workspaceId": "ws_aaaaaaaaaaaaaaaaaaaa", "workspaceName": "ws_aaaaaaaaaaaaaaaaaaaa"})
    );
    assert!(
        events(&mut b)
            .as_array()
            .unwrap()
            .contains(&json!({"type": "accessChanged"}))
    );
}

#[test]
fn a_grant_goes_from_pending_to_approved_with_the_cap_that_was_picked() {
    let mut b = bridge();
    signed_in(&mut b);
    let fx = access(&mut b, json!({"type": "show", "screen": "agents"}));
    assert_eq!(requests(&fx), vec![json!({"type": "fetchGrants"})]);
    let body = json!({"grants": [{"id": GRANT, "label": "Claude", "state": "pending", "cap": ["read", "change", "delete"], "createdAt": T}]});
    answer(
        &mut b,
        json!({"route": "grants", "status": 200, "body": body.to_string()}),
    );
    let row = state(&b)["agents"]["rows"][0].clone();
    assert_eq!(row["status"], "pending");
    assert_eq!(row["chosen"], json!(["read"]));
    assert_eq!(row["can"], json!(["approve", "deny"]));
    assert_eq!(
        row["lines"][0],
        json!({"tier": "read", "text": "See your designs (Read)", "granted": true, "locked": true})
    );
    access(
        &mut b,
        json!({"type": "pickTier", "id": GRANT, "tier": "delete", "on": true}),
    );
    let fx = access(
        &mut b,
        json!({"type": "grant", "id": GRANT, "action": "approve"}),
    );
    assert_eq!(
        requests(&fx),
        vec![json!({"type": "grant", "id": GRANT, "action": "approve", "cap": ["read", "delete"]})]
    );
    assert_eq!(state(&b)["agents"]["rows"][0]["busy"], true);
}

#[test]
fn an_approval_is_answered_with_approve_or_deny_and_the_wire_refuses_every_other_word() {
    let mut b = bridge();
    signed_in(&mut b);
    access(&mut b, json!({"type": "show", "screen": "approvals"}));
    access(&mut b, json!({"type": "tick", "nowMs": T}));
    let body = json!({"approvals": [{"id": APPROVAL, "actor": "agent:gr_aaaaaaaaaaaaaaaaaaaa", "file": "file_dev", "kind": "remove_node",
                                     "nodeId": "f1", "state": "pending", "createdAt": T, "expiresAt": T + 900_000}]});
    answer(
        &mut b,
        json!({"route": "approvals", "nowMs": T, "status": 200, "body": body.to_string()}),
    );
    assert_eq!(
        state(&b)["approvals"]["rows"][0]["can"],
        json!(["approve", "deny"])
    );
    for word in ["always", "approveAlways", "allow"] {
        let bad =
            json!({"type": "access", "op": {"type": "decide", "id": APPROVAL, "decision": word}});
        let e = b.dispatch(&bad.to_string()).expect_err(word);
        assert!(e.starts_with("action:"), "{e}");
    }
    let fx = access(
        &mut b,
        json!({"type": "decide", "id": APPROVAL, "decision": "approve"}),
    );
    assert_eq!(
        requests(&fx),
        vec![json!({"type": "decide", "id": APPROVAL, "decision": "approve"})]
    );
}

#[test]
fn an_action_outside_the_types_is_an_error_string_and_changes_nothing() {
    let mut b = bridge();
    let before = state(&b);
    for op in [
        json!({"type": "nope"}),
        json!({"type": "show", "screen": "settings"}),
        json!({"type": "pickTier", "id": GRANT, "tier": "admin", "on": true}),
        json!({"type": "grant", "id": GRANT, "action": "delete"}),
        json!({"type": "show", "screen": "agents", "extra": 1}),
        json!({"type": "tick", "nowMs": -1}),
    ] {
        let bad = json!({"type": "access", "op": op});
        let e = b.dispatch(&bad.to_string()).expect_err(&bad.to_string());
        assert!(e.starts_with("action:"), "{e}");
    }
    let bad = json!({"type": "wire", "wire": {"kind": "access", "answer": {"route": "elsewhere", "status": 200, "body": ""}}});
    assert!(
        b.dispatch(&bad.to_string())
            .unwrap_err()
            .starts_with("action:")
    );
    assert_eq!(state(&b), before);
}

#[test]
fn a_refusal_comes_as_an_event_with_the_code_and_a_401_signs_out() {
    let mut b = bridge();
    events(&mut b);
    access(&mut b, json!({"type": "show", "screen": "agents"}));
    assert_eq!(
        events(&mut b),
        json!([{"type": "refused", "code": "not_signed_in"}])
    );
    signed_in(&mut b);
    answer(
        &mut b,
        json!({"route": "grants", "status": 401, "body": ""}),
    );
    assert_eq!(state(&b)["session"], json!({"state": "signedOut"}));
}
