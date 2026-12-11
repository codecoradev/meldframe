//! The approvals of the access screens at the app seam (ADR-0022, slice 18): which rows show and when one goes (at its
//! time, whether the server says so or not), Approve once and Deny and nothing else, one request for each answer with the
//! row busy until it comes, the read that follows an `approval_required` refusal, and the polling of an open screen.

#![cfg(feature = "access")]

// Under WASM these tests run through wasm-bindgen-test (`just wasm-test`), from the same source as the native run.
#[cfg(target_arch = "wasm32")]
use wasm_bindgen_test::wasm_bindgen_test as test;

mod access_common;
mod common;

use access_common::*;
use common::Loopback;
use meldframe_app::{
    AccessAnswer, AccessOp, AccessRequest, AccessScreen, Action, ApprovalDecision, Effect, Frame,
};
use meldframe_app_access::POLL_MS;
use serde_json::json;

const LIFE: u64 = 15 * MIN;

fn rows(l: &Loopback) -> Vec<meldframe_app::ApprovalRow> {
    l.app.state().access.approvals.rows.clone()
}

#[test]
fn only_pending_rows_that_are_not_past_their_time_show_and_the_oldest_comes_first() {
    let mut l = Loopback::live();
    let mut decided = approval(3, T, T + LIFE);
    decided["state"] = json!("approved");
    approvals_with(
        &mut l,
        vec![
            approval(1, T - 2 * MIN, T + LIFE),
            approval(2, T - 9 * MIN, T + 5 * MIN),
            decided,
            approval(4, T - 16 * MIN, T - MIN),
            approval(5, T - 9 * MIN, T + LIFE),
            approval(6, T, T),
        ],
    );
    // 2 and 5 share a time and are told apart by the id; 4 and 6 are past their time; 3 is not pending
    assert_eq!(approval_ids(&l), vec![aid(2), aid(5), aid(1)]);
    let row = &rows(&l)[2];
    assert_eq!(row.file, "file_dev");
    assert_eq!(row.kind, "remove_node");
    assert_eq!(row.node_id, "n1");
    assert_eq!(row.actor.actor, "agent:gr_aaaaaaaaaaaaaaaaaaab");
    assert_eq!(
        row.can,
        vec![ApprovalDecision::Approve, ApprovalDecision::Deny]
    );
}

#[test]
fn a_row_goes_from_the_screen_at_its_time_without_the_server_saying_so() {
    let mut l = Loopback::live();
    approvals_with(
        &mut l,
        vec![approval(1, T, T + 10 * MIN), approval(2, T, T + LIFE)],
    );
    op(
        &mut l,
        AccessOp::Tick {
            now_ms: T + 10 * MIN - 1,
        },
    );
    assert_eq!(approval_ids(&l), vec![aid(1), aid(2)]);
    op(
        &mut l,
        AccessOp::Tick {
            now_ms: T + 10 * MIN,
        },
    );
    assert_eq!(approval_ids(&l), vec![aid(2)]);
    op(&mut l, AccessOp::Tick { now_ms: T + LIFE });
    assert!(approval_ids(&l).is_empty());
}

#[test]
fn an_expired_row_cannot_be_answered_and_is_taken_away() {
    let mut l = Loopback::live();
    approvals_with(&mut l, vec![approval(1, T, T + 10 * MIN)]);
    // the shell's clock has not ticked yet, but the answer's own clock puts the row past its time
    approvals_answer(&mut l, T + 11 * MIN, vec![approval(1, T, T + 10 * MIN)]);
    assert!(approval_ids(&l).is_empty());
    approvals_answer(&mut l, T, vec![approval(2, T, T + 10 * MIN)]);
    op(
        &mut l,
        AccessOp::Tick {
            now_ms: T + 12 * MIN,
        },
    );
    assert!(decide(&mut l, 2, ApprovalDecision::Approve).is_empty());
    assert_eq!(refusals(&mut l), vec!["not_found"]);
}

#[test]
fn a_late_answer_cannot_bring_back_a_row_the_clock_has_passed() {
    let mut l = Loopback::live();
    approvals_with(&mut l, vec![]);
    op(
        &mut l,
        AccessOp::Tick {
            now_ms: T + 20 * MIN,
        },
    );
    // the answer was made at T (a slow read); the clock of the app has moved on and does not go back
    approvals_answer(&mut l, T, vec![approval(1, T, T + 10 * MIN)]);
    assert!(approval_ids(&l).is_empty());
}

#[test]
fn approving_once_and_denying_are_one_request_each_and_the_row_waits_with_no_buttons() {
    let mut l = Loopback::live();
    approvals_with(
        &mut l,
        vec![approval(1, T, T + LIFE), approval(2, T + 1, T + LIFE)],
    );
    assert!(asks(
        &decide(&mut l, 1, ApprovalDecision::Approve),
        AccessRequest::Decide {
            id: aid(1),
            decision: ApprovalDecision::Approve
        }
    ));
    assert!(asks(
        &decide(&mut l, 2, ApprovalDecision::Deny),
        AccessRequest::Decide {
            id: aid(2),
            decision: ApprovalDecision::Deny
        }
    ));
    for row in rows(&l) {
        assert!(row.busy && row.can.is_empty());
    }
    // a second answer while one is out is refused
    assert!(decide(&mut l, 1, ApprovalDecision::Deny).is_empty());
    assert_eq!(refusals(&mut l), vec!["busy"]);
}

#[test]
fn there_is_no_answer_that_approves_always_and_the_wire_refuses_the_word() {
    for word in ["always", "approveAlways", "allow", "Approve", ""] {
        let op = json!({"type": "decide", "id": aid(1), "decision": word});
        assert!(serde_json::from_value::<AccessOp>(op).is_err(), "{word:?}");
    }
    let ok = json!({"type": "decide", "id": aid(1), "decision": "approve"});
    assert!(serde_json::from_value::<AccessOp>(ok).is_ok());
    // and no row offers more than the two
    let mut l = Loopback::live();
    approvals_with(&mut l, vec![approval(1, T, T + LIFE)]);
    assert_eq!(
        rows(&l)[0].can,
        vec![ApprovalDecision::Approve, ApprovalDecision::Deny]
    );
}

#[test]
fn a_decision_that_went_through_takes_the_row_away_and_reads_the_approvals_again() {
    for status in [200, 204] {
        let mut l = Loopback::live();
        approvals_with(
            &mut l,
            vec![approval(1, T, T + LIFE), approval(2, T, T + LIFE)],
        );
        decide(&mut l, 1, ApprovalDecision::Approve);
        let fx = wire(
            &mut l,
            AccessAnswer::Approval {
                id: aid(1),
                decision: ApprovalDecision::Approve,
                status,
                body: String::new(),
            },
        );
        assert_eq!(approval_ids(&l), vec![aid(2)]);
        assert!(asks(&fx, AccessRequest::FetchApprovals {}));
        assert!(refusals(&mut l).is_empty());
    }
}

#[test]
fn a_row_the_server_no_longer_knows_or_that_was_decided_elsewhere_goes_and_says_why() {
    for (status, code) in [(404, "not_found"), (409, "conflict"), (410, "expired")] {
        let mut l = Loopback::live();
        approvals_with(&mut l, vec![approval(1, T, T + LIFE)]);
        decide(&mut l, 1, ApprovalDecision::Deny);
        let body = json!({"error": {"code": code}}).to_string();
        let fx = wire(
            &mut l,
            AccessAnswer::Approval {
                id: aid(1),
                decision: ApprovalDecision::Deny,
                status,
                body,
            },
        );
        assert!(approval_ids(&l).is_empty(), "{status}");
        assert_eq!(refusals(&mut l), vec![code], "{status}");
        assert!(asks(&fx, AccessRequest::FetchApprovals {}));
    }
}

#[test]
fn another_failure_frees_the_row_to_be_answered_again() {
    let mut l = Loopback::live();
    approvals_with(&mut l, vec![approval(1, T, T + LIFE)]);
    decide(&mut l, 1, ApprovalDecision::Approve);
    let fx = wire(
        &mut l,
        AccessAnswer::Approval {
            id: aid(1),
            decision: ApprovalDecision::Approve,
            status: 503,
            body: "<html>bad gateway</html>".into(),
        },
    );
    assert_eq!(refusals(&mut l), vec!["unavailable"]);
    assert!(requests(&fx).is_empty());
    assert!(!rows(&l)[0].busy);
    assert!(asks(
        &decide(&mut l, 1, ApprovalDecision::Approve),
        AccessRequest::Decide {
            id: aid(1),
            decision: ApprovalDecision::Approve
        }
    ));
}

#[test]
fn an_id_that_is_not_an_approval_id_is_refused_before_anything_is_sent() {
    let mut l = Loopback::live();
    approvals_with(&mut l, vec![approval(1, T, T + LIFE)]);
    for id in [
        "",
        "apr_1",
        "gr_aaaaaaaaaaaaaaaaaaaa",
        "apr_0000000000000000000000000000000G",
        "apr_000000000000000000000000000000000",
    ] {
        let fx = op(
            &mut l,
            AccessOp::Decide {
                id: id.into(),
                decision: ApprovalDecision::Approve,
            },
        );
        assert!(fx.is_empty(), "{id}");
    }
    assert_eq!(refusals(&mut l), vec!["invalid_id"; 5]);
    assert!(!rows(&l)[0].busy);
}

#[test]
fn a_decision_that_is_out_stays_marked_when_the_approvals_are_read_again() {
    let mut l = Loopback::live();
    approvals_with(&mut l, vec![approval(1, T, T + LIFE)]);
    decide(&mut l, 1, ApprovalDecision::Approve);
    approvals_answer(&mut l, T + 1, vec![approval(1, T, T + LIFE)]);
    assert!(rows(&l)[0].busy && rows(&l)[0].can.is_empty());
}

#[test]
fn a_hundred_approvals_show_and_more_than_that_is_not_the_servers() {
    let id = |n: u64| approval(n, T + n, T + LIFE);
    let mut l = Loopback::live();
    approvals_with(&mut l, (1..=100).map(id).collect());
    assert_eq!(rows(&l).len(), 100);
    assert_eq!(l.app.state().access.approvals.error, None);
    op(&mut l, AccessOp::Retry {});
    approvals_answer(&mut l, T, (1..=101).map(id).collect());
    assert_eq!(
        l.app.state().access.approvals.error.as_deref(),
        Some("unavailable")
    );
    assert_eq!(rows(&l).len(), 100, "the rows stay as they were");
}

#[test]
fn a_refusal_of_an_op_that_needs_approval_reads_the_approvals_once() {
    let mut l = Loopback::live();
    sign_in(&mut l);
    let fx = l.app.dispatch(Action::Move {
        id: "r1".into(),
        x: 3.0,
        y: 0.0,
    });
    let key = fx
        .iter()
        .find_map(|e| match e {
            Effect::SendOps { ops } => Some(ops[0].key.clone()),
            _ => None,
        })
        .expect("sent");
    let rejected = l.app.dispatch(Action::Frame {
        now_ms: 5,
        frame: Frame::Rejected {
            key,
            code: "approval_required".into(),
            retryable: false,
        },
    });
    assert!(asks(&rejected, AccessRequest::FetchApprovals {}));
    // the read is out: the same need asks nothing more until it is answered
    assert!(op(&mut l, AccessOp::ApprovalRequired {}).is_empty());
    approvals_answer(&mut l, T, vec![approval(1, T, T + LIFE)]);
    assert_eq!(approval_ids(&l), vec![aid(1)]);
}

#[test]
fn a_refusal_that_needs_no_approval_or_nobody_signed_in_reads_nothing() {
    let mut l = Loopback::live();
    assert!(op(&mut l, AccessOp::ApprovalRequired {}).is_empty());
    assert!(!changed(&mut l));
    sign_in(&mut l);
    let fx = l.app.dispatch(Action::Move {
        id: "r1".into(),
        x: 3.0,
        y: 0.0,
    });
    let key = fx
        .iter()
        .find_map(|e| match e {
            Effect::SendOps { ops } => Some(ops[0].key.clone()),
            _ => None,
        })
        .expect("sent");
    let rejected = l.app.dispatch(Action::Frame {
        now_ms: 5,
        frame: Frame::Rejected {
            key,
            code: "conflict".into(),
            retryable: false,
        },
    });
    assert!(requests(&rejected).is_empty());
}

#[test]
fn an_open_screen_is_read_again_every_five_seconds_and_a_closed_one_is_not() {
    let mut l = Loopback::live();
    approvals_with(&mut l, vec![]);
    // the first look arms the timer; the screen was read when it opened
    assert!(op(&mut l, AccessOp::Tick { now_ms: T + 1 }).is_empty());
    assert!(
        op(
            &mut l,
            AccessOp::Tick {
                now_ms: T + POLL_MS
            }
        )
        .is_empty()
    );
    let due = op(
        &mut l,
        AccessOp::Tick {
            now_ms: T + 1 + POLL_MS,
        },
    );
    assert!(asks(&due, AccessRequest::FetchApprovals {}));
    // the read is out: the next period asks nothing while it is not answered
    assert!(
        op(
            &mut l,
            AccessOp::Tick {
                now_ms: T + 2 * POLL_MS + 1
            }
        )
        .is_empty()
    );
    approvals_answer(&mut l, T + 2 * POLL_MS + 2, vec![]);
    assert!(
        !op(
            &mut l,
            AccessOp::Tick {
                now_ms: T + 3 * POLL_MS + 2
            }
        )
        .is_empty()
    );
    approvals_answer(&mut l, T + 3 * POLL_MS + 3, vec![]);
    op(
        &mut l,
        AccessOp::Hide {
            screen: AccessScreen::Approvals,
        },
    );
    assert!(
        op(
            &mut l,
            AccessOp::Tick {
                now_ms: T + 9 * POLL_MS
            }
        )
        .is_empty()
    );
}

#[test]
fn both_open_screens_are_read_by_the_one_timer() {
    let mut l = Loopback::live();
    agents_with(&mut l, vec![]);
    open_screen(&mut l, AccessScreen::Approvals);
    approvals_answer(&mut l, T, vec![]);
    // The sign-in read armed the background period at `now_ms: 0`; the sign-in read is long past due at `T` (an hour later), so
    // this tick is the background read (grants and approvals both), and the next re-arms for the period in force, which the open
    // screens make the short one.
    let background = op(&mut l, AccessOp::Tick { now_ms: T });
    assert!(asks(&background, AccessRequest::FetchGrants {}));
    assert!(asks(&background, AccessRequest::FetchApprovals {}));
    grants_answer(&mut l, vec![]);
    approvals_answer(&mut l, T, vec![]);
    let fx = op(
        &mut l,
        AccessOp::Tick {
            now_ms: T + 1 + POLL_MS,
        },
    );
    assert!(asks(&fx, AccessRequest::FetchGrants {}));
    assert!(asks(&fx, AccessRequest::FetchApprovals {}));
}

#[test]
fn a_clock_that_steps_back_does_not_keep_the_screen_from_being_read() {
    let mut l = Loopback::live();
    approvals_with(&mut l, vec![]);
    op(&mut l, AccessOp::Tick { now_ms: T + 1 });
    // an hour back: the timer is set again from the new time
    let back = T - 60 * MIN;
    assert!(op(&mut l, AccessOp::Tick { now_ms: back }).is_empty());
    let due = op(
        &mut l,
        AccessOp::Tick {
            now_ms: back + POLL_MS,
        },
    );
    assert!(asks(&due, AccessRequest::FetchApprovals {}));
}

#[test]
fn the_app_timer_drives_the_access_timer() {
    let mut l = Loopback::live();
    approvals_with(&mut l, vec![approval(1, T, T + 10 * MIN)]);
    l.app.dispatch(Action::Tick { now_ms: T + 1 });
    let fx = l.app.dispatch(Action::Tick {
        now_ms: T + 1 + POLL_MS,
    });
    assert!(asks(&fx, AccessRequest::FetchApprovals {}));
    l.app.dispatch(Action::Tick {
        now_ms: T + 10 * MIN,
    });
    assert!(approval_ids(&l).is_empty());
}
