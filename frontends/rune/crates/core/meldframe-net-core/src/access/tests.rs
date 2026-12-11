use super::*;
use crate::routes::Call;
use meldframe_app_model::{ApprovalDecision, Tier};

const GRANT: &str = "gr_aaaaaaaaaaaaaaaaaaaa";
const APPROVAL: &str = "apr_00000000000000000000000000000001";

fn grant(action: GrantAction, cap: Option<Vec<Tier>>) -> Call {
    access_call(
        &AccessRequest::Grant {
            id: GRANT.into(),
            action,
            cap,
        },
        0,
    )
    .expect("a call")
}

fn shape(c: &Call) -> (Method, &str, Option<&str>) {
    (c.method, c.path.as_str(), c.body.as_deref())
}

fn wire_of(a: Action) -> AccessAnswer {
    match a {
        Action::Wire {
            wire: Wire::Access { answer },
        } => answer,
        other => panic!("not an access answer: {other:?}"),
    }
}

#[test]
fn the_session_and_the_lists_are_reads_with_no_body() {
    for (request, path) in [
        (AccessRequest::FetchSession {}, "/v1/session"),
        (AccessRequest::FetchGrants {}, "/v1/grants"),
        (AccessRequest::FetchApprovals {}, "/v1/approvals"),
    ] {
        let c = access_call(&request, 0).expect("a call");
        assert_eq!(shape(&c), (Method::Get, path, None), "{request:?}");
    }
}

#[test]
fn the_sign_in_is_no_request_because_the_browser_leaves() {
    assert!(access_call(&AccessRequest::SignIn {}, 0).is_none());
    assert_eq!(LOGIN_PATH, "/v1/auth/login");
}

#[test]
fn sign_out_is_an_empty_body_for_this_sign_in_and_all_true_for_every_one() {
    let one = access_call(&AccessRequest::SignOut { all: false }, 0).expect("a call");
    assert_eq!(shape(&one), (Method::Post, "/v1/session/logout", None));
    let all = access_call(&AccessRequest::SignOut { all: true }, 0).expect("a call");
    assert_eq!(
        shape(&all),
        (Method::Post, "/v1/session/logout", Some(r#"{"all":true}"#))
    );
}

#[test]
fn approve_and_allow_again_carry_the_cap_and_the_other_steps_none() {
    let cap = Some(vec![Tier::Read, Tier::Delete]);
    let body = Some(r#"{"cap":["read","delete"]}"#);
    assert_eq!(
        shape(&grant(GrantAction::Approve, cap.clone())),
        (
            Method::Post,
            "/v1/grants/gr_aaaaaaaaaaaaaaaaaaaa/approve",
            body
        )
    );
    assert_eq!(
        shape(&grant(GrantAction::AllowAgain, cap)),
        (
            Method::Post,
            "/v1/grants/gr_aaaaaaaaaaaaaaaaaaaa/allow-again",
            body
        )
    );
    assert_eq!(
        shape(&grant(GrantAction::Deny, None)),
        (
            Method::Post,
            "/v1/grants/gr_aaaaaaaaaaaaaaaaaaaa/deny",
            None
        )
    );
    assert_eq!(
        shape(&grant(GrantAction::Revoke, None)),
        (Method::Delete, "/v1/grants/gr_aaaaaaaaaaaaaaaaaaaa", None)
    );
    assert_eq!(
        shape(&grant(GrantAction::RetryRevoke, None)),
        (
            Method::Post,
            "/v1/grants/gr_aaaaaaaaaaaaaaaaaaaa/retry-revoke",
            None
        )
    );
}

#[test]
fn a_cap_is_never_sent_with_a_step_that_takes_none() {
    let c = grant(GrantAction::Deny, Some(vec![Tier::Read]));
    assert_eq!(c.body, None);
}

#[test]
fn a_decision_is_one_word_and_only_approve_or_deny() {
    for (decision, word) in [
        (ApprovalDecision::Approve, "approve"),
        (ApprovalDecision::Deny, "deny"),
    ] {
        let c = access_call(
            &AccessRequest::Decide {
                id: APPROVAL.into(),
                decision,
            },
            0,
        )
        .expect("a call");
        assert_eq!(
            shape(&c),
            (
                Method::Post,
                "/v1/approvals/apr_00000000000000000000000000000001/decision",
                Some(format!(r#"{{"decision":"{word}"}}"#).as_str())
            )
        );
    }
}

#[test]
fn an_id_is_one_encoded_segment_so_it_cannot_leave_its_route() {
    let c = access_call(
        &AccessRequest::Decide {
            id: "../../x?y".into(),
            decision: ApprovalDecision::Deny,
        },
        0,
    )
    .expect("a call");
    assert_eq!(c.path, "/v1/approvals/..%2F..%2Fx%3Fy/decision");
}

#[test]
fn an_answer_goes_back_as_it_came_with_its_status_and_text_unread() {
    let c = grant(GrantAction::Revoke, None);
    let a = wire_of((c.answer)(409, "not read".into()));
    assert_eq!(
        a,
        AccessAnswer::Grant {
            id: GRANT.into(),
            action: GrantAction::Revoke,
            status: 409,
            body: "not read".into()
        }
    );
    let now_ms = 1_700_000_000_123;
    let c = access_call(&AccessRequest::FetchSession {}, now_ms).expect("a call");
    assert_eq!(
        wire_of((c.answer)(200, "{}".into())),
        AccessAnswer::Session {
            status: 200,
            body: "{}".into(),
            now_ms,
        }
    );
    assert_eq!(
        wire_of(c.failure),
        AccessAnswer::Session {
            status: 0,
            body: String::new(),
            now_ms,
        }
    );
}

#[test]
fn the_approvals_answer_carries_the_clock_of_the_request() {
    let c = access_call(&AccessRequest::FetchApprovals {}, 1_700_000_000_123).expect("a call");
    assert_eq!(
        wire_of((c.answer)(200, "{}".into())),
        AccessAnswer::Approvals {
            now_ms: 1_700_000_000_123,
            status: 200,
            body: "{}".into()
        }
    );
    assert_eq!(
        wire_of(c.failure),
        AccessAnswer::Approvals {
            now_ms: 1_700_000_000_123,
            status: 0,
            body: String::new()
        }
    );
}

#[test]
fn a_request_with_no_answer_is_the_same_route_with_status_zero_for_every_kind() {
    let calls = [
        access_call(&AccessRequest::FetchSession {}, 0),
        access_call(&AccessRequest::SignOut { all: false }, 0),
        access_call(&AccessRequest::FetchGrants {}, 0),
        Some(grant(GrantAction::Approve, Some(vec![Tier::Read]))),
        access_call(
            &AccessRequest::Decide {
                id: APPROVAL.into(),
                decision: ApprovalDecision::Approve,
            },
            0,
        ),
    ];
    for c in calls.into_iter().map(|c| c.expect("a call")) {
        match wire_of(c.failure) {
            AccessAnswer::Session { status, body, .. }
            | AccessAnswer::SignOut { status, body }
            | AccessAnswer::Grants { status, body }
            | AccessAnswer::Grant { status, body, .. }
            | AccessAnswer::Approval { status, body, .. } => {
                assert_eq!((status, body.as_str()), (0, ""));
            }
            other => panic!("{other:?}"),
        }
    }
}

#[test]
fn the_failure_of_a_grant_step_names_its_row_and_step() {
    let c = grant(GrantAction::AllowAgain, Some(vec![Tier::Read]));
    assert_eq!(
        wire_of(c.failure),
        AccessAnswer::Grant {
            id: GRANT.into(),
            action: GrantAction::AllowAgain,
            status: 0,
            body: String::new()
        }
    );
}

#[test]
fn the_login_address_carries_the_page_to_come_back_to_as_one_encoded_value() {
    assert_eq!(
        login_path("/?live=1&file=a b"),
        "/v1/auth/login?return_to=%2F%3Flive%3D1%26file%3Da%20b"
    );
    assert_eq!(login_path(""), "/v1/auth/login?return_to=");
}
