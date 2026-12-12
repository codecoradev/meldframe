//! The session of the access screens at the app seam (ADR-0022, slice 18): who is signed in, a `401` anywhere, an answer
//! that is not the server's, and the screens that wait for a person to be signed in. The shell hands over the status and
//! the text; the app layer reads them.

#![cfg(feature = "access")]

// Under WASM these tests run through wasm-bindgen-test (`just wasm-test`), from the same source as the native run.
#[cfg(target_arch = "wasm32")]
use wasm_bindgen_test::wasm_bindgen_test as test;

mod access_common;
mod common;

use access_common::*;
use common::Loopback;
use meldframe_app::{
    AccessAnswer, AccessOp, AccessRequest, AccessScreen, Action, Event, GrantAction, SessionState,
};
use serde_json::json;

fn session(l: &mut Loopback, status: u16, body: &str) {
    wire(
        l,
        AccessAnswer::Session {
            status,
            body: body.into(),
            now_ms: 0,
        },
    );
}

#[test]
fn the_state_starts_unknown_and_nothing_is_asked_until_the_shell_asks() {
    let l = Loopback::live();
    let s = &l.app.state().access;
    assert_eq!(s.session, SessionState::Unknown {});
    assert!(!s.agents.open && !s.approvals.open);
    assert!(s.agents.rows.is_empty() && s.approvals.rows.is_empty());
}

#[test]
fn checking_the_session_and_signing_in_and_out_are_requests_of_the_shell() {
    let mut l = Loopback::live();
    assert!(asks(
        &op(&mut l, AccessOp::CheckSession {}),
        AccessRequest::FetchSession {}
    ));
    assert!(asks(
        &op(&mut l, AccessOp::SignIn {}),
        AccessRequest::SignIn {}
    ));
    // there is nobody to sign out
    assert!(op(&mut l, AccessOp::SignOut { all: false }).is_empty());
    assert_eq!(refusals(&mut l), vec!["not_signed_in"]);
    sign_in(&mut l);
    assert!(asks(
        &op(&mut l, AccessOp::SignOut { all: true }),
        AccessRequest::SignOut { all: true }
    ));
}

#[test]
fn a_session_answer_signs_the_person_in_with_the_actor_of_the_person_and_ids_for_names() {
    let mut l = Loopback::live();
    session(&mut l, 200, &session_body());
    assert!(changed(&mut l));
    let SessionState::SignedIn {
        person_id,
        actor,
        name,
        workspace_id,
        workspace_name,
    } = l.app.state().access.session.clone()
    else {
        panic!("signed in")
    };
    assert_eq!(person_id, PERSON);
    assert_eq!(actor, format!("person:{PERSON}"));
    // the server sends no names: the ids are shown in their place
    assert_eq!(name, PERSON);
    assert_eq!(workspace_id, WORKSPACE);
    assert_eq!(workspace_name, WORKSPACE);
}

#[test]
fn a_body_that_is_not_the_servers_is_unavailable_and_signs_nobody_in() {
    for body in [
        "",
        "<html>bad gateway</html>",
        "{}",
        r#"{"workspace":"ws_aaaaaaaaaaaaaaaaaaaa","actor":"person:per_short","tiers":[]}"#,
        r#"{"workspace":"gr_aaaaaaaaaaaaaaaaaaaa","actor":"person:per_aaaaaaaaaaaaaaaaaaaa","tiers":[]}"#,
        // an actor that is not a person's (an agent's, or a bare id)
        r#"{"workspace":"ws_aaaaaaaaaaaaaaaaaaaa","actor":"agent:gr_aaaaaaaaaaaaaaaaaaaa","tiers":[]}"#,
        r#"{"workspace":"ws_aaaaaaaaaaaaaaaaaaaa","actor":"per_aaaaaaaaaaaaaaaaaaaa","tiers":[]}"#,
        r#"{"workspace":{"id":"ws_aaaaaaaaaaaaaaaaaaaa"},"actor":"person:per_aaaaaaaaaaaaaaaaaaaa"}"#,
        // the shape of an older guess, with a person and a workspace as objects
        r#"{"person":{"id":"per_aaaaaaaaaaaaaaaaaaaa"},"workspace":{"id":"ws_aaaaaaaaaaaaaaaaaaaa"}}"#,
    ] {
        let mut l = Loopback::live();
        session(&mut l, 200, body);
        assert_eq!(
            l.app.state().access.session,
            SessionState::Unavailable {
                code: "unavailable".into()
            },
            "{body}"
        );
    }
}

#[test]
fn an_error_answer_without_a_session_keeps_the_code_of_the_server() {
    let mut l = Loopback::live();
    session(
        &mut l,
        404,
        r#"{"error":{"code":"not_found","message":"no such route"}}"#,
    );
    assert_eq!(
        l.app.state().access.session,
        SessionState::Unavailable {
            code: "not_found".into()
        }
    );
    // a code that is not a short word is not kept
    session(
        &mut l,
        500,
        r#"{"error":{"code":"<script>alert(1)</script>"}}"#,
    );
    assert_eq!(
        l.app.state().access.session,
        SessionState::Unavailable {
            code: "unavailable".into()
        }
    );
}

#[test]
fn a_401_means_signed_out_and_the_screens_and_their_timer_go() {
    let mut l = Loopback::live();
    agents_with(&mut l, vec![grant(0, "active", &["read"], T)]);
    op(
        &mut l,
        AccessOp::Show {
            screen: AccessScreen::Approvals,
        },
    );
    op(&mut l, AccessOp::Tick { now_ms: T });
    assert!(!l.app.state().access.agents.rows.is_empty());
    session(&mut l, 401, "");
    let s = &l.app.state().access;
    assert_eq!(s.session, SessionState::SignedOut {});
    assert!(s.agents.rows.is_empty() && !s.agents.open && !s.agents.loaded);
    assert!(!s.approvals.open);
    // nothing is polled any more, however long the clock runs on
    assert!(
        op(
            &mut l,
            AccessOp::Tick {
                now_ms: T + 60 * MIN
            }
        )
        .is_empty()
    );
}

#[test]
fn a_401_to_any_route_signs_the_person_out() {
    let answers = [
        AccessAnswer::Grants {
            status: 401,
            body: String::new(),
        },
        AccessAnswer::Grant {
            id: gid(0),
            action: GrantAction::Revoke,
            status: 401,
            body: String::new(),
        },
        AccessAnswer::Approvals {
            now_ms: T,
            status: 401,
            body: String::new(),
        },
        AccessAnswer::Approval {
            id: aid(1),
            decision: meldframe_app::ApprovalDecision::Deny,
            status: 401,
            body: String::new(),
        },
        AccessAnswer::SignOut {
            status: 401,
            body: String::new(),
        },
    ];
    for answer in answers {
        let mut l = Loopback::live();
        agents_with(&mut l, vec![grant(0, "active", &["read"], T)]);
        wire(&mut l, answer);
        assert_eq!(l.app.state().access.session, SessionState::SignedOut {});
        assert!(l.app.state().access.agents.rows.is_empty());
    }
}

#[test]
fn a_failed_look_at_the_session_does_not_sign_out_a_person_who_is_signed_in() {
    let mut l = Loopback::live();
    agents_with(&mut l, vec![grant(0, "active", &["read"], T)]);
    session(&mut l, 503, r#"{"error":{"code":"unavailable"}}"#);
    session(&mut l, 200, "<html>");
    assert!(matches!(
        l.app.state().access.session,
        SessionState::SignedIn { .. }
    ));
    assert_eq!(l.app.state().access.agents.rows.len(), 1);
}

#[test]
fn a_session_answer_for_the_same_person_reads_the_open_screens_again_and_for_another_it_forgets_theirs()
 {
    let mut l = Loopback::live();
    agents_with(&mut l, vec![grant(0, "active", &["read"], T)]);
    // a read is out for the open screen: the same person keeps the rows and asks nothing more
    assert!(l.app.state().access.agents.loaded);
    let fx = wire(
        &mut l,
        AccessAnswer::Session {
            status: 200,
            body: session_body(),
            now_ms: 0,
        },
    );
    assert!(asks(&fx, AccessRequest::FetchGrants {}));
    assert_eq!(l.app.state().access.agents.rows.len(), 1);
    // another person: nothing of the first one's stays on screen
    let other = session_of("per_bbbbbbbbbbbbbbbbbbbb", WORKSPACE);
    wire(
        &mut l,
        AccessAnswer::Session {
            status: 200,
            body: other,
            now_ms: 0,
        },
    );
    assert!(l.app.state().access.agents.rows.is_empty());
    assert!(!l.app.state().access.agents.loaded);
}

#[test]
fn the_screens_refuse_to_open_and_the_other_steps_refuse_while_nobody_is_signed_in() {
    let mut l = Loopback::live();
    for screen in [AccessScreen::Agents, AccessScreen::Approvals] {
        assert!(open_screen(&mut l, screen).is_empty());
    }
    assert!(press(&mut l, 0, GrantAction::Revoke).is_empty());
    assert!(decide(&mut l, 1, meldframe_app::ApprovalDecision::Deny).is_empty());
    assert!(op(&mut l, AccessOp::Retry {}).is_empty());
    assert_eq!(refusals(&mut l), vec!["not_signed_in"; 5]);
    assert!(!l.app.state().access.agents.open);
}

#[test]
fn answers_that_come_while_nobody_is_signed_in_are_stale_and_change_nothing() {
    let mut l = Loopback::live();
    grants_answer(&mut l, vec![grant(0, "active", &["read"], T)]);
    approvals_answer(&mut l, T, vec![approval(1, T, T + 15 * MIN)]);
    wire(
        &mut l,
        AccessAnswer::Grant {
            id: gid(0),
            action: GrantAction::Revoke,
            status: 200,
            body: String::new(),
        },
    );
    let s = &l.app.state().access;
    assert!(s.agents.rows.is_empty() && s.approvals.rows.is_empty());
    assert_eq!(s.session, SessionState::Unknown {});
}

#[test]
fn a_sign_out_answer_ends_the_session_for_a_success_and_refuses_with_the_code_otherwise() {
    let mut l = Loopback::live();
    agents_with(&mut l, vec![grant(0, "active", &["read"], T)]);
    wire(
        &mut l,
        AccessAnswer::SignOut {
            status: 500,
            body: r#"{"error":{"code":"internal"}}"#.into(),
        },
    );
    assert!(matches!(
        l.app.state().access.session,
        SessionState::SignedIn { .. }
    ));
    assert_eq!(refusals(&mut l), vec!["internal"]);
    wire(
        &mut l,
        AccessAnswer::SignOut {
            status: 204,
            body: String::new(),
        },
    );
    assert_eq!(l.app.state().access.session, SessionState::SignedOut {});
    assert!(l.app.state().access.agents.rows.is_empty());
}

#[test]
fn the_event_comes_when_what_a_front_end_reads_changed_and_not_for_the_timer() {
    let mut l = Loopback::live();
    sign_in(&mut l);
    assert!(changed(&mut l));
    open_screen(&mut l, AccessScreen::Agents);
    assert!(changed(&mut l), "loading is shown");
    // a timer tick that reads nothing again changes nothing a front end draws
    op(&mut l, AccessOp::Tick { now_ms: T });
    assert!(
        !l.events
            .iter()
            .any(|e| matches!(e, Event::AccessChanged {}))
    );
    // the same session answered twice is no change
    sign_in(&mut l);
    changed(&mut l);
    sign_in(&mut l);
    assert!(!changed(&mut l));
}

#[test]
fn an_access_action_is_answered_while_the_connection_is_halted() {
    let mut l = Loopback::live();
    l.send(meldframe_app::Action::Wire {
        wire: meldframe_app::Wire::ConnectRefused {
            now_ms: 5,
            status: 403,
            body: json!({"error": {"code": "client_too_old", "message": "update the app", "retryable": false}}).to_string()
        }
    });
    assert_eq!(l.app.state().connection, meldframe_app::Connection::Halted);
    assert!(asks(
        &op(&mut l, AccessOp::CheckSession {}),
        AccessRequest::FetchSession {}
    ));
    sign_in(&mut l);
    assert!(matches!(
        l.app.state().access.session,
        SessionState::SignedIn { .. }
    ));
}

#[test]
fn a_connection_lost_while_signed_in_asks_who_is_signed_in() {
    // The provider can end a sign-in with nothing the page sees but a socket that is refused: a lost connection is the one moment the
    // app has to ask the server again whether the person is still signed in, and a 401 then ends the session.
    let mut l = Loopback::live();
    sign_in(&mut l);
    let fx = l.send(Action::Disconnected {});
    assert!(asks(&fx, AccessRequest::FetchSession {}));
    session(&mut l, 401, "");
    assert_eq!(l.app.state().access.session, SessionState::SignedOut {});
    // a server that answers it still holds the session: the person stays signed in
    let mut l = Loopback::live();
    sign_in(&mut l);
    l.send(Action::Disconnected {});
    session(&mut l, 200, &session_body());
    assert!(matches!(
        l.app.state().access.session,
        SessionState::SignedIn { .. }
    ));
}

#[test]
fn every_lost_attempt_asks_again_and_nobody_else_is_asked_about() {
    let mut l = Loopback::live();
    sign_in(&mut l);
    l.send(Action::Disconnected {});
    // the backoff is over, the attempt fails: the same question again
    l.send(Action::Reconnect { now_ms: 1_000 });
    assert!(asks(
        &l.send(Action::Disconnected {}),
        AccessRequest::FetchSession {}
    ));
    // a page nobody is signed in on (not asked, signed out, a server that has no sign-in) asks nothing of a lost connection
    let mut unknown = Loopback::live();
    assert!(requests(&unknown.send(Action::Disconnected {})).is_empty());
    let mut out = Loopback::live();
    sign_in(&mut out);
    session(&mut out, 401, "");
    assert!(requests(&out.send(Action::Disconnected {})).is_empty());
    let mut none = Loopback::live();
    session(&mut none, 404, "");
    assert!(requests(&none.send(Action::Disconnected {})).is_empty());
}
