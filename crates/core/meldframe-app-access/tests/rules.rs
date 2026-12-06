//! The rules of `meldframe-app-access` on a bare `AccessState`, with no app around it: the shape of the ids, the code of an
//! error, the limits, and one walk through a screen with the answers written as the shell hands them over. The app seam
//! (`crates/app/meldframe-app/tests/access_*.rs`) holds the rest.

// Under WASM these tests run through wasm-bindgen-test (`just wasm-test`), from the same source as the native run.
#[cfg(target_arch = "wasm32")]
use wasm_bindgen_test::wasm_bindgen_test as test;

use meldframe_app_access::{
    MAX_APPROVALS, MAX_GRANTS, POLL_MS, apply, error_code, is_approval_id, is_code, is_grant_id,
    is_person_id, is_workspace_id,
};
use meldframe_app_model::{
    AccessAnswer, AccessOp, AccessRequest, AccessScreen, AccessState, ApprovalDecision, Effect,
    Event, GrantAction, SessionState, Tier,
};
use serde_json::json;

fn asked(request: AccessRequest) -> serde_json::Value {
    json!([serde_json::to_value(Effect::Access { request }).unwrap()])
}

fn fx_json(fx: &[Effect]) -> serde_json::Value {
    serde_json::to_value(fx).unwrap()
}

fn run(s: &mut AccessState, op: AccessOp) -> (Vec<Effect>, Vec<Event>) {
    let mut events = Vec::new();
    let fx = apply(s, op, &mut events);
    (fx, events)
}

fn answered(s: &mut AccessState, answer: AccessAnswer) -> (Vec<Effect>, Vec<Event>) {
    run(s, AccessOp::Answered { answer })
}

#[test]
fn the_ids_have_the_shape_of_the_identity_store() {
    let b32 = "abcdefghijklmnopqrst";
    assert!(is_person_id(&format!("per_{b32}")));
    assert!(is_workspace_id(&format!("ws_{b32}")));
    assert!(is_grant_id(&format!("gr_{b32}")));
    assert!(is_grant_id("gr_234567abcdefghijklmn"));
    assert!(is_approval_id(&format!(
        "apr_{}",
        "0123456789abcdef".repeat(2)
    )));
    // each prefix is its own: an id of one kind is not an id of another
    assert!(!is_grant_id(&format!("per_{b32}")));
    assert!(!is_person_id(&format!("gr_{b32}")));
    assert!(!is_approval_id(&format!("gr_{b32}")));
    for bad in [
        "",
        "gr_",
        "gr_abcdefghijklmnopqrs",
        "gr_abcdefghijklmnopqrstu",
        "gr_ABCDEFGHIJKLMNOPQRST",
        "gr_abcdefghijklmnopqrs0",
        "gr_abcdefghijklmnopqrs1",
        "gr_abcdefghijklmnopqrs8",
        "gr_abcdefghijklmnopqrs\u{200b}",
        " gr_abcdefghijklmnopqrst",
        "gr_abcdefghijklmnopqrst\n",
    ] {
        assert!(!is_grant_id(bad), "{bad:?}");
    }
    for bad in [
        "apr_",
        "apr_0123456789abcdef0123456789abcde",
        "apr_0123456789abcdef0123456789abcdef0",
        "apr_0123456789ABCDEF0123456789ABCDEF",
        "apr_0123456789abcdef0123456789abcdeg",
    ] {
        assert!(!is_approval_id(bad), "{bad:?}");
    }
}

#[test]
fn the_code_of_an_error_is_a_short_word_or_unavailable() {
    assert_eq!(error_code(r#"{"error":{"code":"not_found"}}"#), "not_found");
    assert_eq!(
        error_code(r#"{"error":{"code":"quota_ops_per_minute"}}"#),
        "quota_ops_per_minute"
    );
    for body in [
        "",
        "null",
        "[]",
        r#"{"error":"x"}"#,
        r#"{"error":{"code":5}}"#,
        r#"{"error":{"code":"Not Found"}}"#,
        r#"{"error":{"code":"E_TOO_LONG"}}"#,
        r#"{"error":{"code":"_x"}}"#,
        "<html>",
    ] {
        assert_eq!(error_code(body), "unavailable", "{body}");
    }
    assert!(is_code(&"a".repeat(64)) && !is_code(&"a".repeat(65)));
    assert!(is_code("a1_b") && !is_code("1a") && !is_code("") && !is_code("a-b"));
}

#[test]
fn the_limits_are_the_servers() {
    assert_eq!(MAX_APPROVALS, 100);
    assert_eq!(MAX_GRANTS, 200);
    assert_eq!(POLL_MS, 5_000);
}

#[test]
fn a_screen_on_a_bare_state_from_sign_in_to_a_revoke() {
    let mut s = AccessState::default();
    assert_eq!(s.session, SessionState::Unknown {});
    let who = json!({"person": {"id": "per_aaaaaaaaaaaaaaaaaaaa", "name": "Ada"},
                     "workspace": {"id": "ws_aaaaaaaaaaaaaaaaaaaa", "name": "Home"}});
    let (fx, ev) = answered(
        &mut s,
        AccessAnswer::Session {
            status: 200,
            body: who.to_string(),
        },
    );
    assert!(fx.is_empty());
    assert_eq!(ev, vec![Event::AccessChanged {}]);

    let (fx, _) = run(
        &mut s,
        AccessOp::Show {
            screen: AccessScreen::Agents,
        },
    );
    assert_eq!(fx_json(&fx), asked(AccessRequest::FetchGrants {}));

    let grants = json!({"grants": [{"id": "gr_aaaaaaaaaaaaaaaaaaaa", "label": "Claude", "state": "pending",
                                    "tierCap": ["read", "change"], "createdAtMs": 5}]});
    answered(
        &mut s,
        AccessAnswer::Grants {
            status: 200,
            body: grants.to_string(),
        },
    );
    let id = "gr_aaaaaaaaaaaaaaaaaaaa";
    run(
        &mut s,
        AccessOp::PickTier {
            id: id.into(),
            tier: Tier::Change,
            on: true,
        },
    );
    let (fx, _) = run(
        &mut s,
        AccessOp::Grant {
            id: id.into(),
            action: GrantAction::Approve,
        },
    );
    let want = AccessRequest::Grant {
        id: id.into(),
        action: GrantAction::Approve,
        cap: Some(vec![Tier::Read, Tier::Change]),
    };
    assert_eq!(fx_json(&fx), asked(want));
    assert!(s.agents.rows[0].busy);
    // the identity store answers; the list is read again and shows the grant active
    let (fx, _) = answered(
        &mut s,
        AccessAnswer::Grant {
            id: id.into(),
            action: GrantAction::Approve,
            status: 200,
            body: "{}".into(),
        },
    );
    assert_eq!(fx_json(&fx), asked(AccessRequest::FetchGrants {}));
}

#[test]
fn approve_once_and_deny_are_the_only_words_of_a_decision() {
    for ok in ["approve", "deny"] {
        let op =
            json!({"type": "decide", "id": "apr_00000000000000000000000000000000", "decision": ok});
        assert!(serde_json::from_value::<AccessOp>(op).is_ok(), "{ok}");
    }
    for bad in [
        "always",
        "approveAlways",
        "approve_always",
        "allow",
        "revoke",
    ] {
        let op = json!({"type": "decide", "id": "apr_00000000000000000000000000000000", "decision": bad});
        assert!(serde_json::from_value::<AccessOp>(op).is_err(), "{bad}");
    }
    assert_eq!(
        serde_json::to_value(ApprovalDecision::Approve).unwrap(),
        json!("approve")
    );
}

#[test]
fn the_tiers_have_the_words_of_the_wire_and_an_order() {
    assert_eq!(
        serde_json::to_value([Tier::Read, Tier::Change, Tier::Delete]).unwrap(),
        json!(["read", "change", "delete"])
    );
    assert!(Tier::Read < Tier::Change && Tier::Change < Tier::Delete);
    assert!(serde_json::from_value::<Tier>(json!("admin")).is_err());
}

#[test]
fn the_clock_is_not_part_of_the_state_a_front_end_reads() {
    let mut s = AccessState::default();
    run(&mut s, AccessOp::Tick { now_ms: 12_345 });
    let v = serde_json::to_value(&s).unwrap();
    assert!(v.get("clock").is_none(), "{v}");
}
