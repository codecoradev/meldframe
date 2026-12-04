//! The contract cases for the revoke at the identity provider: the queue, the answers, the backoff, the give-up and the
//! retry the person forces (ADR-0022).

use super::fixtures::{HOUR, T0, admit, approved, client, pending, person, ticket};
use crate::{
    Admission, GrantId, GrantState, IdentityError, IdentityStore, IdpRevoke, RevokeAnswer,
    RevokeReason, TierCap,
};

/// Revoking an active grant ends it at the time of the call with the reason, and queues the call to the provider, due at
/// once and with no attempt made.
pub fn revoking_an_active_grant_queues_the_call_at_once(store: &mut impl IdentityStore) {
    let who = person(store, 1);
    let made = approved(store, &who, "client-a", T0, 1);
    let rev = store
        .revoke_grant(&who.person.id, &made.id, T0 + 10)
        .unwrap();
    assert_eq!(rev.state, GrantState::Revoked);
    assert_eq!(rev.revoke_reason, Some(RevokeReason::Revoked));
    assert_eq!((rev.revoked_ms, rev.confirmed_ms), (Some(T0 + 10), None));
    assert_eq!(
        (rev.idp_revoke, rev.attempts, rev.next_attempt_ms),
        (IdpRevoke::Queued, 0, Some(T0 + 10))
    );
    assert_eq!(store.grant(&made.id), Ok(Some(rev)));
    assert_eq!(store.due_revokes(T0 + 9, 10), Ok(vec![]));
    let due = store.due_revokes(T0 + 10, 10).unwrap();
    assert_eq!(due.len(), 1);
    assert_eq!(
        (&due[0].grant, due[0].attempts, due[0].due_ms),
        (&made.id, 0, T0 + 10)
    );
    // The job names the person's subject and the client in full: the provider's revoke is asked with both.
    assert_eq!(due[0].subject, who.person.subject);
    assert_eq!(due[0].client, client("client-a"));
}

/// Revoking a grant that is revoked already changes nothing: the first time and the queue stay.
pub fn revoking_twice_changes_nothing(store: &mut impl IdentityStore) {
    let who = person(store, 1);
    let made = approved(store, &who, "client-a", T0, 1);
    let first = store
        .revoke_grant(&who.person.id, &made.id, T0 + 10)
        .unwrap();
    store
        .record_revoke(&made.id, RevokeAnswer::NotConfirmed, T0 + 11)
        .unwrap();
    let before = store.grant(&made.id).unwrap().unwrap();
    let again = store
        .revoke_grant(&who.person.id, &made.id, T0 + 500)
        .unwrap();
    assert_eq!(again, before);
    assert_eq!(again.revoked_ms, first.revoked_ms);
    assert_eq!(again.attempts, 1);
}

/// The calls that are due come earliest first, at most `limit`, none before their time; a grant that is not revoked, one
/// that was denied and one already confirmed are not on the list.
pub fn due_revokes_come_earliest_first_and_only_when_due(store: &mut impl IdentityStore) {
    let who = person(store, 1);
    let ids: Vec<GrantId> = (1..=4u8)
        .map(|n| approved(store, &who, &format!("client-{n}"), T0, n).id)
        .collect();
    let pend = pending(store, &who, "client-p", T0, 9);
    let p = &who.person.id;
    store.revoke_grant(p, &ids[2], T0 + 30).unwrap();
    store.revoke_grant(p, &ids[0], T0 + 10).unwrap();
    store.revoke_grant(p, &ids[1], T0 + 20).unwrap();
    store.revoke_grant(p, &ids[3], T0 + 40).unwrap();
    store.deny_grant(p, &pend.id, T0 + 5).unwrap();
    store
        .record_revoke(&ids[3], RevokeAnswer::Confirmed, T0 + 41)
        .unwrap();
    let due = |store: &dyn IdentityStore, now: u64, limit: usize| -> Vec<GrantId> {
        store
            .due_revokes(now, limit)
            .unwrap()
            .into_iter()
            .map(|j| j.grant)
            .collect()
    };
    assert_eq!(due(store, T0 + 9, 10), vec![]);
    assert_eq!(
        due(store, T0 + 25, 10),
        vec![ids[0].clone(), ids[1].clone()]
    );
    assert_eq!(
        due(store, T0 + 100, 10),
        vec![ids[0].clone(), ids[1].clone(), ids[2].clone()]
    );
    assert_eq!(
        due(store, T0 + 100, 2),
        vec![ids[0].clone(), ids[1].clone()]
    );
    assert_eq!(due(store, T0 + 100, 0), vec![]);
}

/// A confirmation is final: `confirmed_ms` is the time of the answer, the attempt is counted, nothing is due, and an
/// answer that arrives again changes nothing.
pub fn a_confirmed_revoke_is_final(store: &mut impl IdentityStore) {
    let who = person(store, 1);
    let made = approved(store, &who, "client-a", T0, 1);
    store
        .revoke_grant(&who.person.id, &made.id, T0 + 10)
        .unwrap();
    let done = store
        .record_revoke(&made.id, RevokeAnswer::Confirmed, T0 + 20)
        .unwrap();
    assert_eq!(done.idp_revoke, IdpRevoke::Confirmed);
    assert_eq!(
        (done.confirmed_ms, done.attempts, done.next_attempt_ms),
        (Some(T0 + 20), 1, None)
    );
    assert_eq!(store.due_revokes(T0 + 100 * HOUR, 10), Ok(vec![]));
    let again = store
        .record_revoke(&made.id, RevokeAnswer::NotConfirmed, T0 + 30)
        .unwrap();
    assert_eq!(again, done);
    let twice = store
        .record_revoke(&made.id, RevokeAnswer::Confirmed, T0 + 40)
        .unwrap();
    assert_eq!(twice.confirmed_ms, Some(T0 + 20));
}

/// An answer for a grant that is not there is refused; one for a grant that owes no call (pending, active) is left as it is.
pub fn an_answer_for_a_grant_that_owes_no_call_changes_nothing(store: &mut impl IdentityStore) {
    let who = person(store, 1);
    assert_eq!(
        store.record_revoke(&ticket(77).id, RevokeAnswer::Confirmed, T0),
        Err(IdentityError::UnknownGrant)
    );
    let pend = pending(store, &who, "client-p", T0, 1);
    let act = approved(store, &who, "client-a", T0, 2);
    for grant in [pend, act] {
        let left = store
            .record_revoke(&grant.id, RevokeAnswer::Confirmed, T0 + 1)
            .unwrap();
        assert_eq!(left, store.grant(&grant.id).unwrap().unwrap());
        assert_eq!((left.confirmed_ms, left.attempts), (None, 0));
    }
}

/// An answer that is not a confirmation counts an attempt and schedules the next by the backoff of 5 seconds, 30 seconds,
/// 5 minutes, 30 minutes and then 2 hours, until the next would fall more than 24 hours after the revoke; then the calls
/// stop as failed, and the deny stays.
pub fn an_answer_that_is_not_a_confirmation_backs_off_and_gives_up_after_a_day(
    store: &mut impl IdentityStore,
) {
    let who = person(store, 1);
    let made = approved(store, &who, "client-a", T0, 1);
    let revoked = T0 + 100;
    store
        .revoke_grant(&who.person.id, &made.id, revoked)
        .unwrap();
    let waits = [
        5_000, 30_000, 300_000, 1_800_000, 7_200_000, 7_200_000, 7_200_000,
    ];
    let mut now = revoked;
    for (n, wait) in waits.into_iter().enumerate() {
        let g = store
            .record_revoke(&made.id, RevokeAnswer::NotConfirmed, now)
            .unwrap();
        assert_eq!(
            (g.attempts, g.idp_revoke),
            (u32::try_from(n).unwrap() + 1, IdpRevoke::Queued)
        );
        assert_eq!(g.next_attempt_ms, Some(now + wait));
        assert_eq!(store.due_revokes(now + wait - 1, 10), Ok(vec![]));
        assert_eq!(store.due_revokes(now + wait, 10).unwrap().len(), 1);
        now += wait;
    }
    let mut last = store.grant(&made.id).unwrap().unwrap();
    while last.idp_revoke == IdpRevoke::Queued {
        let due = last.next_attempt_ms.expect("a queued call has a time");
        assert!(due <= revoked + 24 * HOUR);
        now = due;
        last = store
            .record_revoke(&made.id, RevokeAnswer::NotConfirmed, now)
            .unwrap();
    }
    assert_eq!(
        (last.idp_revoke, last.next_attempt_ms),
        (IdpRevoke::Failed, None)
    );
    assert!(now + 2 * HOUR > revoked + 24 * HOUR);
    assert_eq!(store.due_revokes(now + 100 * HOUR, 10), Ok(vec![]));
    // Failed lifts nothing: only a confirmation or the person does.
    assert!(matches!(
        admit(store, &who, "client-a", now + HOUR, now + HOUR, 2),
        Admission::Revoked(_)
    ));
    // A late answer for a call that is no longer owed is left alone.
    let late = store
        .record_revoke(&made.id, RevokeAnswer::Confirmed, now + 1)
        .unwrap();
    assert_eq!(
        (late.idp_revoke, late.confirmed_ms),
        (IdpRevoke::Failed, None)
    );
}

/// A confirmation never precedes the revoke it confirms: a clock that went back must not make the bound smaller.
pub fn a_confirmation_never_precedes_the_revoke_it_confirms(store: &mut impl IdentityStore) {
    let who = person(store, 1);
    let made = approved(store, &who, "client-a", T0, 1);
    store
        .revoke_grant(&who.person.id, &made.id, T0 + HOUR)
        .unwrap();
    let done = store
        .record_revoke(&made.id, RevokeAnswer::Confirmed, T0)
        .unwrap();
    assert_eq!(done.confirmed_ms, Some(T0 + HOUR));
}

/// The person may force a call again for a grant whose calls failed or are still queued: it is queued, due now, with
/// its attempts counted from the start. A confirmed, cancelled or never owed call, and a grant that is not revoked,
/// cannot be retried.
pub fn the_person_may_force_a_retry_of_a_failed_or_queued_call(store: &mut impl IdentityStore) {
    let who = person(store, 1);
    let p = &who.person.id;
    let made = approved(store, &who, "client-a", T0, 1);
    store.revoke_grant(p, &made.id, T0 + 1).unwrap();
    store
        .record_revoke(&made.id, RevokeAnswer::NotConfirmed, T0 + 2)
        .unwrap();
    let queued = store.retry_revoke(p, &made.id, T0 + 3).unwrap();
    assert_eq!(
        (queued.idp_revoke, queued.attempts, queued.next_attempt_ms),
        (IdpRevoke::Queued, 0, Some(T0 + 3))
    );
    // Run it into the ground, then force it again.
    let mut now = T0 + 3;
    loop {
        let g = store
            .record_revoke(&made.id, RevokeAnswer::NotConfirmed, now)
            .unwrap();
        match g.next_attempt_ms {
            Some(due) => now = due,
            None => break,
        }
    }
    assert_eq!(
        store.grant(&made.id).unwrap().unwrap().idp_revoke,
        IdpRevoke::Failed
    );
    let again = store.retry_revoke(p, &made.id, now + 1).unwrap();
    assert_eq!((again.idp_revoke, again.attempts), (IdpRevoke::Queued, 0));
    // Confirmed: nothing to retry.
    store
        .record_revoke(&made.id, RevokeAnswer::Confirmed, now + 2)
        .unwrap();
    let not = |s| Err(IdentityError::NotRetryable(s));
    assert_eq!(
        store.retry_revoke(p, &made.id, now + 3),
        not(IdpRevoke::Confirmed)
    );
    // A denied grant owes no call; a grant that is not revoked is in the wrong state.
    let pend = pending(store, &who, "client-p", T0, 2);
    let act = approved(store, &who, "client-b", T0, 3);
    assert_eq!(
        store.retry_revoke(p, &act.id, now),
        Err(IdentityError::WrongState(GrantState::Active))
    );
    assert_eq!(
        store.retry_revoke(p, &pend.id, now),
        Err(IdentityError::WrongState(GrantState::Pending))
    );
    store.deny_grant(p, &pend.id, now).unwrap();
    assert_eq!(store.retry_revoke(p, &pend.id, now), not(IdpRevoke::None));
}

/// Allow again cancels a call that gave up as well as one still queued, so a call the person forces later cannot revoke
/// the refresh tokens of the grant they allowed.
pub fn allow_again_cancels_a_call_that_gave_up(store: &mut impl IdentityStore) {
    let who = person(store, 1);
    let p = &who.person.id;
    let made = approved(store, &who, "client-a", T0, 1);
    let revoked = T0 + 100;
    store.revoke_grant(p, &made.id, revoked).unwrap();
    let mut last = store.grant(&made.id).unwrap().unwrap();
    while last.idp_revoke == IdpRevoke::Queued {
        let due = last.next_attempt_ms.expect("a queued call has a time");
        last = store
            .record_revoke(&made.id, RevokeAnswer::NotConfirmed, due)
            .unwrap();
    }
    assert_eq!(last.idp_revoke, IdpRevoke::Failed);
    let allowed = revoked + 30 * HOUR;
    store
        .allow_again(p, &made.id, TierCap::read_only(), &ticket(2), allowed)
        .unwrap();
    let old = store.grant(&made.id).unwrap().unwrap();
    assert_eq!(
        (old.idp_revoke, old.next_attempt_ms),
        (IdpRevoke::Cancelled, None)
    );
    assert_eq!(
        store.retry_revoke(p, &made.id, allowed + 1),
        Err(IdentityError::NotRetryable(IdpRevoke::Cancelled))
    );
}
