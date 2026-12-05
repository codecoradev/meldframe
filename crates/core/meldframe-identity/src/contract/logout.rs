//! The contract cases for the ways a session ends: signing out, signing out everywhere, the back-channel logout, a
//! disabled person and the janitor (ADR-0022).

use super::fixtures::{
    HOUR, ISSUER, T0, alive, attempt_name, begin, limits, new_attempt, new_session, person,
    session_name,
};
use crate::{
    DisabledPerson, IdentityError, IdentityStore, NewSession, Purged, SessionName, SignedIn,
};

fn begin_with_sid(store: &mut impl IdentityStore, who: &SignedIn, n: u32, sid: Option<&str>) {
    let new = NewSession::new(
        session_name(n),
        who.person.id.clone(),
        who.workspace.clone(),
        sid,
    )
    .expect("a session");
    store
        .start_session(new, T0 + u64::from(n), &limits())
        .unwrap();
}

/// Two people: the first has sessions 1 (`sid-a`), 2 (`sid-b`) and 3 (no sid); the second has 4 (`sid-a`).
fn logout_fixture(store: &mut impl IdentityStore) -> (SignedIn, SignedIn) {
    let (a, b) = (person(store, 1), person(store, 2));
    begin_with_sid(store, &a, 1, Some("sid-a"));
    begin_with_sid(store, &a, 2, Some("sid-b"));
    begin_with_sid(store, &a, 3, None);
    begin_with_sid(store, &b, 4, Some("sid-a"));
    (a, b)
}

fn names(ns: &[u32]) -> Vec<SessionName> {
    ns.iter().map(|n| session_name(*n)).collect()
}

fn survivors(store: &impl IdentityStore, now: u64) -> Vec<u32> {
    (1..=4).filter(|n| alive(store, *n, now)).collect()
}

/// Ending a session is once: the first call ends it, and a second, or a call for a name that is not there, ends nothing.
pub fn ending_a_session_is_once(store: &mut impl IdentityStore) {
    let who = person(store, 1);
    begin(store, &who, 1, T0);
    assert_eq!(store.end_session(&session_name(1), T0 + 5), Ok(true));
    assert!(!alive(store, 1, T0 + 5));
    assert_eq!(store.end_session(&session_name(1), T0 + 9), Ok(false));
    assert_eq!(store.end_session(&session_name(2), T0 + 9), Ok(false));
}

/// Signing out everywhere ends every session of the person that has not ended, the ones over their limits included,
/// names them oldest first, and leaves another person's alone; a second call names none.
pub fn signing_out_everywhere_names_what_it_ended_and_touches_nobody_else(
    store: &mut impl IdentityStore,
) {
    let (a, b) = (person(store, 1), person(store, 2));
    begin(store, &a, 1, T0);
    begin(store, &a, 2, T0 + 9 * HOUR);
    begin(store, &a, 3, T0 + 9 * HOUR);
    begin(store, &b, 4, T0 + 9 * HOUR);
    store
        .end_session(&session_name(3), T0 + 9 * HOUR + 1)
        .unwrap();
    let ended = store.end_sessions_of(&a.person.id, T0 + 9 * HOUR + 2);
    assert_eq!(ended, Ok(names(&[1, 2])));
    assert_eq!(
        store.end_sessions_of(&a.person.id, T0 + 9 * HOUR + 3),
        Ok(vec![])
    );
    assert!(alive(store, 4, T0 + 9 * HOUR + 3));
    assert_eq!(
        store.end_sessions_of(&crate::NewIds::from_entropy(&[7; 26]).person, T0),
        Ok(vec![])
    );
}

/// A logout that names a session id ends the sessions that have it at this issuer, and with a `sub` only the ones of
/// the person it names.
pub fn a_logout_by_session_id_ends_those_sessions(store: &mut impl IdentityStore) {
    logout_fixture(store);
    // The sid alone: the two sessions of any person that carry it.
    let ended = store.end_for_logout(ISSUER, None, Some("sid-a"), T0 + 100);
    assert_eq!(ended, Ok(names(&[1, 4])));
    assert_eq!(survivors(store, T0 + 100), vec![2, 3]);
    // A second logout names nothing more.
    let again = store.end_for_logout(ISSUER, None, Some("sid-a"), T0 + 101);
    assert_eq!(again, Ok(vec![]));
}

/// With a `sub` and a `sid`, a session of another person that has the same `sid` is left alone.
pub fn a_logout_by_subject_and_session_id_ends_only_that_persons_session(
    store: &mut impl IdentityStore,
) {
    logout_fixture(store);
    let ended = store.end_for_logout(ISSUER, Some("user1"), Some("sid-a"), T0 + 100);
    assert_eq!(ended, Ok(names(&[1])));
    assert_eq!(survivors(store, T0 + 100), vec![2, 3, 4]);
}

/// A logout with a `sub` and no `sid` ends every session of the person, and only theirs.
pub fn a_logout_by_subject_ends_every_session_of_that_person(store: &mut impl IdentityStore) {
    logout_fixture(store);
    let ended = store.end_for_logout(ISSUER, Some("user1"), None, T0 + 100);
    assert_eq!(ended, Ok(names(&[1, 2, 3])));
    assert_eq!(survivors(store, T0 + 100), vec![4]);
}

/// Failing closed: a `sub` whose `sid` matches no session of theirs ends every session of the person, and a `sid` that
/// is only another person's ends nothing of that other person.
pub fn a_logout_that_matches_no_session_ends_every_session_of_the_subject(
    store: &mut impl IdentityStore,
) {
    logout_fixture(store);
    let ended = store.end_for_logout(ISSUER, Some("user1"), Some("sid-unknown"), T0 + 100);
    assert_eq!(ended, Ok(names(&[1, 2, 3])));
    assert_eq!(survivors(store, T0 + 100), vec![4]);

    let c = person(store, 3);
    begin_with_sid(store, &c, 5, None);
    // `sid-a` is the second person's, and the subject is the third's: the third loses every session, the second none.
    let ended = store.end_for_logout(ISSUER, Some("user3"), Some("sid-a"), T0 + 200);
    assert_eq!(ended, Ok(names(&[5])));
    assert!(alive(store, 4, T0 + 200));
}

/// A logout with neither a subject nor a session id has no target, and ends nothing.
pub fn a_logout_with_no_target_is_refused_and_ends_nothing(store: &mut impl IdentityStore) {
    logout_fixture(store);
    assert_eq!(
        store.end_for_logout(ISSUER, None, None, T0 + 100),
        Err(IdentityError::NoLogoutTarget)
    );
    assert_eq!(survivors(store, T0 + 100), vec![1, 2, 3, 4]);
}

/// A logout is scoped to its issuer: the same `sid` or `sub` at another issuer names nothing here. Unknown names, a
/// subject with a hidden character and sessions that ended already end nothing and are not named.
pub fn a_logout_is_scoped_to_its_issuer_and_ends_nothing_it_cannot_name(
    store: &mut impl IdentityStore,
) {
    logout_fixture(store);
    let other = "https://other.example/";
    assert_eq!(
        store.end_for_logout(other, None, Some("sid-a"), T0 + 100),
        Ok(vec![])
    );
    assert_eq!(
        store.end_for_logout(other, Some("user1"), None, T0 + 100),
        Ok(vec![])
    );
    assert_eq!(
        store.end_for_logout(ISSUER, Some("nobody"), None, T0 + 100),
        Ok(vec![])
    );
    assert_eq!(
        store.end_for_logout(ISSUER, None, Some("sid-none"), T0 + 100),
        Ok(vec![])
    );
    // A subject that no person can have names nobody, even beside a `sid` that matches.
    let hidden = store.end_for_logout(ISSUER, Some("user\u{202e}1"), Some("sid-a"), T0 + 100);
    assert_eq!(hidden, Ok(vec![]));
    assert_eq!(survivors(store, T0 + 100), vec![1, 2, 3, 4]);
    // A session that ended is not named again.
    store.end_session(&session_name(1), T0 + 101).unwrap();
    assert_eq!(
        store.end_for_logout(ISSUER, None, Some("sid-a"), T0 + 102),
        Ok(names(&[4]))
    );
}

/// Disabling a person ends every session they have and says which, so that the caller revokes them in the authenticator;
/// the second call names none and nothing of another person ends.
pub fn disabling_a_person_ends_their_sessions(store: &mut impl IdentityStore) {
    let (a, b) = (person(store, 1), person(store, 2));
    begin(store, &a, 1, T0);
    begin(store, &a, 2, T0 + 1);
    begin(store, &b, 3, T0 + 1);
    let done = store.disable(&a.person.id, T0 + 5).unwrap();
    assert_eq!(done.sessions, names(&[1, 2]));
    assert!(done.grants.is_empty());
    assert!(!alive(store, 1, T0 + 5) && !alive(store, 2, T0 + 5));
    assert!(alive(store, 3, T0 + 5));
    assert_eq!(
        store.disable(&a.person.id, T0 + 6),
        Ok(DisabledPerson::default())
    );
}

/// The janitor removes sessions that ended or passed a limit and attempts that expired, counts them, and leaves what
/// is live; a name it removed is free again.
pub fn purge_removes_what_ended_or_passed_a_limit_and_frees_the_name(
    store: &mut impl IdentityStore,
) {
    let who = person(store, 1);
    begin(store, &who, 1, T0);
    begin(store, &who, 2, T0);
    begin(store, &who, 3, T0 + 7 * HOUR);
    store.end_session(&session_name(1), T0 + 10).unwrap();
    let now = T0 + 9 * HOUR;
    store
        .begin_login(&attempt_name(1), new_attempt(1), T0)
        .unwrap();
    store
        .begin_login(&attempt_name(2), new_attempt(2), now - 1)
        .unwrap();
    assert_eq!(
        store.purge(now, &limits()),
        Ok(Purged {
            sessions: 2,
            attempts: 1
        })
    );
    assert!(alive(store, 3, now));
    assert!(store.take_login(&attempt_name(1)).unwrap().is_none());
    assert!(store.take_login(&attempt_name(2)).unwrap().is_some());
    assert_eq!(store.purge(now, &limits()), Ok(Purged::default()));
    // The purged names can be used again; the live one cannot.
    assert!(
        store
            .start_session(new_session(&who, 1), now, &limits())
            .is_ok()
    );
    assert_eq!(
        store.start_session(new_session(&who, 3), now, &limits()),
        Err(IdentityError::IdTaken)
    );
}
