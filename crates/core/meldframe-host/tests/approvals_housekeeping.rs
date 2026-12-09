//! E2.4: the owner can list what waits, and finished approvals do not pile up in memory.

use common::*;
use meldframe_host::approvals::{ApprovalState, Approvals, Verdict};

#[path = "approvals_common/mod.rs"]
mod common;

/// A signed-in person, the only kind that answers an approval.
fn person(workspace: &str, actor: &str) -> meldframe_host::Principal {
    meldframe_host::Principal::person(workspace, actor)
}

/// The view an answer takes: a person has one.
fn own_ref(p: &meldframe_host::Principal) -> meldframe_principal::PersonRef<'_> {
    p.as_person().expect("a person")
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
    use meldframe_host::approvals::{AnswerError, DecideError};
    let (room, mut approvals) = (room(), Approvals::new(TTL));
    let id = ask(&mut approvals, &room, "k1", "f", 10);
    // The requester's own actor, even as a person: its own answer does not count.
    let own_person = person("ws_1", &who().actor);
    let own = approvals
        .answer(own_ref(&own_person), &id, true, 20)
        .unwrap_err();
    assert_eq!(own, AnswerError::OwnRequest { id: id.clone() });
    let other = person("ws_other", "owner:x");
    let unknown = approvals
        .answer(own_ref(&other), &id, true, 20)
        .unwrap_err();
    assert_eq!(
        unknown,
        AnswerError::Decide(DecideError::Unknown { id: id.clone() })
    );
    let owner = person("ws_1", "owner:o");
    let done = approvals.answer(own_ref(&owner), &id, false, 20).unwrap();
    assert_eq!(done.state, ApprovalState::Denied);
    assert_eq!(approvals.decisions()[0].by.as_deref(), Some("owner:o"));
}

#[test]
fn only_a_person_has_a_person_ref_whatever_the_actor_is_called() {
    // `answer` takes a `PersonRef`, and `as_person` makes one for a person's credential only: an agent has none to
    // pass, whatever its actor says (`tests/ui` shows that a plain `Principal` does not compile).
    for actor in ["agent:b", "owner:o", "person:per_abc"] {
        assert!(who_is(actor).as_person().is_none(), "{actor}");
    }
    let (room, mut approvals) = (room(), Approvals::new(TTL));
    let id = ask(&mut approvals, &room, "k1", "f", 10);
    assert_eq!(approvals.pending("ws_1").len(), 1);
    assert!(approvals.get(&id).is_some());
    assert!(approvals.decisions().is_empty());
}

fn who_is(actor: &str) -> meldframe_host::Principal {
    meldframe_host::Principal::new("ws_1", actor)
}

#[test]
fn a_grant_that_ends_denies_the_open_approvals_of_its_agent_and_of_nobody_else() {
    let (room, mut approvals) = (room(), Approvals::new(TTL));
    let pending = ask(&mut approvals, &room, "k1", "f", 10);
    let approved = ask(&mut approvals, &room, "k2", "g", 10);
    let owner = person("ws_1", "owner:o");
    approvals
        .answer(own_ref(&owner), &approved, true, 20)
        .unwrap();
    let used_up = ask(&mut approvals, &room, "k3", "h", 10);
    approvals
        .decide(&used_up, Verdict::Deny, "owner:o", 20)
        .unwrap();
    // Another actor's, and another workspace's, are not the grant's.
    let op = add("k1", "n", "frame", None);
    let elsewhere = meldframe_host::Principal::new("ws_2", &who().actor);
    let elsewhere = approvals.request(&elsewhere, "f", &op, 10).unwrap();
    let other_actor = who_is("agent:b");
    let other_actor = approvals.request(&other_actor, "f", &op, 10).unwrap();
    assert_eq!(approvals.deny_open_of("ws_1", &who().actor, 30), 2);
    for id in [&pending, &approved, &used_up] {
        assert_eq!(approvals.get(id).unwrap().state, ApprovalState::Denied);
    }
    for id in [&elsewhere, &other_actor] {
        assert_eq!(approvals.get(id).unwrap().state, ApprovalState::Pending);
    }
    // Written once, with no one named, and a second call has nothing left to deny.
    let log: Vec<_> = approvals
        .decisions()
        .iter()
        .filter(|d| d.at == 30)
        .map(|d| (d.approval.as_str(), d.state, d.by.as_deref()))
        .collect();
    assert_eq!(log.len(), 2, "{log:?}");
    assert!(
        log.iter()
            .all(|(_, s, by)| *s == ApprovalState::Denied && by.is_none())
    );
    assert_eq!(approvals.deny_open_of("ws_1", &who().actor, 31), 0);
}
