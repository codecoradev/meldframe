//! E2.4: the owner can list what waits, and finished approvals do not pile up in memory.

use common::*;
use meldframe_approvals::{ApprovalState, Approvals, Verdict};

mod common;

/// A signed-in person, the only kind that answers an approval.
fn person(workspace: &str, actor: &str) -> meldframe_host::Principal {
    meldframe_host::Principal::person(workspace, actor)
}

#[test]
fn pending_lists_only_the_open_approvals_of_one_workspace() {
    let (room, mut approvals) = (room(), Approvals::new(TTL));
    let a = ask(&mut approvals, &room, "k1", "f", 10);
    let b = ask(&mut approvals, &room, "k2", "g", 10);
    approvals.decide(&a, Verdict::Deny, "owner:o", 20).unwrap();
    let ids: Vec<&str> = approvals
        .pending("ws_1")
        .iter()
        .map(|p| p.id.as_str())
        .collect();
    assert_eq!(ids, [b.as_str()]);
    assert!(approvals.pending("ws_other").is_empty());
}

#[test]
fn prune_drops_finished_approvals_after_their_ttl_and_keeps_live_ones() {
    let (room, mut approvals) = (room(), Approvals::new(TTL));
    let denied = ask(&mut approvals, &room, "k1", "f", 10);
    approvals
        .decide(&denied, Verdict::Deny, "owner:o", 20)
        .unwrap();
    let open = ask(&mut approvals, &room, "k2", "g", 150);
    approvals.prune(10 + 2 * TTL - 1);
    assert!(
        approvals.get(&denied).is_some(),
        "a denial holds one more ttl past its time"
    );
    approvals.prune(10 + 2 * TTL);
    assert!(approvals.get(&denied).is_none());
    assert_eq!(approvals.get(&open).unwrap().state, ApprovalState::Pending);
}

#[test]
fn an_id_is_never_reused_after_a_prune() {
    let (room, mut approvals) = (room(), Approvals::new(TTL));
    let first = ask(&mut approvals, &room, "k1", "f", 10);
    approvals.prune(10 + 2 * TTL);
    let second = ask(&mut approvals, &room, "k1", "f", 10 + 2 * TTL + 2);
    assert_ne!(first, second);
}

#[test]
fn the_decision_log_keeps_only_the_newest_entries() {
    let (room, mut approvals) = (room(), Approvals::new(1));
    for i in 0..(Approvals::MAX_DECISIONS + 5) {
        let at = 10 * i as u64;
        ask(&mut approvals, &room, &format!("k{i}"), "f", at);
        // The next call at a later time expires it and logs the expiry.
    }
    approvals.prune(u64::MAX);
    assert_eq!(approvals.decisions().len(), Approvals::MAX_DECISIONS);
}

#[test]
fn an_answer_comes_from_another_actor_of_the_same_workspace() {
    use meldframe_approvals::{AnswerError, DecideError};
    let (room, mut approvals) = (room(), Approvals::new(TTL));
    let id = ask(&mut approvals, &room, "k1", "f", 10);
    // The requester's own actor, even as a person: its own answer does not count.
    let own = approvals
        .answer(&person("ws_1", &who().actor), &id, true, 20)
        .unwrap_err();
    assert_eq!(own, AnswerError::OwnRequest { id: id.clone() });
    let unknown = approvals
        .answer(&person("ws_other", "owner:x"), &id, true, 20)
        .unwrap_err();
    assert_eq!(
        unknown,
        AnswerError::Decide(DecideError::Unknown { id: id.clone() })
    );
    let done = approvals
        .answer(&person("ws_1", "owner:o"), &id, false, 20)
        .unwrap();
    assert_eq!(done.state, ApprovalState::Denied);
    assert_eq!(approvals.decisions()[0].by.as_deref(), Some("owner:o"));
}

#[test]
fn only_a_person_answers_whatever_the_actor_is_called() {
    use meldframe_approvals::AnswerError;
    use meldframe_host::Principal;
    let (room, mut approvals) = (room(), Approvals::new(TTL));
    let id = ask(&mut approvals, &room, "k1", "f", 10);
    for actor in ["agent:b", "owner:o", "person:per_abc"] {
        let agent = Principal::new("ws_1", actor);
        let err = approvals.answer(&agent, &id, true, 20).unwrap_err();
        assert_eq!(err, AnswerError::NotPerson, "{actor}");
    }
    // The requesting agent is no exception, and nothing was decided.
    let own = approvals.answer(&who(), &id, true, 20).unwrap_err();
    assert_eq!(own, AnswerError::NotPerson);
    assert_eq!(approvals.pending("ws_1").len(), 1);
    assert!(approvals.decisions().is_empty());
}
