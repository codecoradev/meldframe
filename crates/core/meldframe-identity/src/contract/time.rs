//! The contract cases for time: a store keeps what a database column keeps (`i64::MAX` milliseconds), and a call that
//! names a later time is refused before it writes anything (ADR-0022).

use super::fixtures::{
    ISSUER, T0, approved, attempt_name, begin, claim, limits, new_attempt, new_session, pending,
    person, session_name, ticket,
};
use crate::{Admission, IdentityError, IdentityStore, MAX_TIME_MS, RevokeAnswer, TierCap};

fn refused<T>(answer: Result<T, IdentityError>) {
    assert!(
        matches!(answer, Err(IdentityError::BadTime)),
        "expected BadTime"
    );
}

/// Every call that takes a time refuses one past `i64::MAX` milliseconds with `BadTime` and changes nothing.
pub fn every_call_that_takes_a_time_refuses_one_past_what_can_be_stored(
    store: &mut impl IdentityStore,
) {
    let who = person(store, 1);
    let p = &who.person.id;
    let (bad, cap) = (MAX_TIME_MS + 1, TierCap::read_only());
    let first = begin(store, &who, 1, T0);
    let act = approved(store, &who, "client-a", T0, 1);
    let pend = pending(store, &who, "client-b", T0, 2);
    store.revoke_grant(p, &act.id, T0 + 1).unwrap();
    let before = store.grants_of(p).unwrap();

    refused(store.start_session(new_session(&who, 2), bad, &limits()));
    refused(store.find_session(&session_name(1), bad, &limits()));
    refused(store.sessions_of(p, bad, &limits()));
    refused(store.touch_session(&session_name(1), bad, &limits()));
    refused(store.end_session(&session_name(1), bad));
    refused(store.end_sessions_of(p, bad));
    refused(store.end_for_logout(ISSUER, Some("user1"), None, bad));
    refused(store.begin_login(&attempt_name(1), new_attempt(1), bad));
    refused(store.purge(bad, &limits()));
    refused(store.disable(p, bad));
    refused(store.admit_token(&claim(&who, "client-c", T0), &ticket(3), bad));
    refused(store.admit_token(&claim(&who, "client-c", bad), &ticket(3), T0));
    refused(store.approve_grant(p, &pend.id, cap, bad));
    refused(store.deny_grant(p, &pend.id, bad));
    refused(store.revoke_grant(p, &act.id, bad));
    refused(store.allow_again(p, &act.id, cap, &ticket(4), bad));
    refused(store.due_revokes(bad, 10));
    refused(store.record_revoke(&act.id, RevokeAnswer::Confirmed, bad));
    refused(store.retry_revoke(p, &act.id, bad));

    assert_eq!(
        store.find_session(&session_name(1), T0, &limits()),
        Ok(Some(first))
    );
    assert_eq!(store.grants_of(p), Ok(before));
    assert_eq!(store.grant(&ticket(3).id), Ok(None));
    assert_eq!(store.take_login(&attempt_name(1)), Ok(None));
    assert!(store.person(p).unwrap().is_some_and(|x| !x.is_disabled()));
    assert_eq!(
        store.find_session(&session_name(2), T0, &limits()),
        Ok(None)
    );
}

/// The largest time a database keeps is taken by every call that can take it: a session begins, is found and touched
/// at it, and a token is judged at it.
pub fn the_largest_storable_time_is_taken(store: &mut impl IdentityStore) {
    let who = person(store, 1);
    let started = store
        .start_session(new_session(&who, 1), MAX_TIME_MS, &limits())
        .unwrap();
    assert_eq!(started.session.created_ms, MAX_TIME_MS);
    assert!(
        store
            .find_session(&session_name(1), MAX_TIME_MS, &limits())
            .unwrap()
            .is_some()
    );
    assert_eq!(
        store.touch_session(&session_name(1), MAX_TIME_MS, &limits()),
        Ok(())
    );
    store
        .begin_login(&attempt_name(1), new_attempt(1), MAX_TIME_MS)
        .unwrap();
    let verdict = store.admit_token(
        &claim(&who, "client-a", MAX_TIME_MS),
        &ticket(1),
        MAX_TIME_MS,
    );
    assert!(matches!(
        verdict,
        Ok(Admission::Pending { created: true, .. })
    ));
}
