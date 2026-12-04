//! The contract cases for sign-in sessions: beginning, the limits at their exact instants, touching, and the cap of ten
//! (ADR-0022).

use super::fixtures::{
    HOUR, MINUTE, T0, alive, begin, ids, limits, new_session, person, session_name,
};
use crate::{IdentityError, IdentityStore, NewSession, SessionName};

/// A session begins at the time of the call with both times equal, is found by its name and nothing else, and reads
/// back the person, the workspace, the provider's session id and the record the authenticator needs.
pub fn a_session_begins_and_is_found_with_its_record(store: &mut impl IdentityStore) {
    let who = person(store, 1);
    let started = store
        .start_session(new_session(&who, 1), T0, &limits())
        .unwrap();
    assert!(started.evicted.is_empty());
    let s = started.session;
    assert_eq!((s.created_ms, s.last_seen_ms, s.ended), (T0, T0, None));
    assert_eq!((&s.person, &s.workspace), (&who.person.id, &who.workspace));
    assert_eq!(s.idp_sid, None);
    assert_eq!(
        store.find_session(&session_name(1), T0, &limits()),
        Ok(Some(s.clone()))
    );
    let record = s.record();
    assert_eq!(record.actor, who.person.id.actor());
    assert_eq!(record.workspace, who.workspace.as_str());
    assert_eq!((record.created_ms, record.last_seen_ms), (T0, T0));
    // The name is a different session's name: nothing else is found.
    assert!(!alive(store, 2, T0));
    // A session id of the provider is kept.
    let with_sid = NewSession::new(
        session_name(3),
        who.person.id.clone(),
        who.workspace.clone(),
        Some("sid-3"),
    )
    .unwrap();
    let kept = store.start_session(with_sid, T0, &limits()).unwrap();
    assert_eq!(kept.session.idp_sid.as_deref(), Some("sid-3"));
}

/// A name that is not a session is `None`, and so is a name whose shape no session has been made with.
pub fn an_unknown_session_is_not_found(store: &mut impl IdentityStore) {
    assert!(!alive(store, 1, T0));
    assert_eq!(store.sessions_of(&ids(1).person, T0, &limits()), Ok(vec![]));
}

/// A session is of a workspace the person is a member of: another person's workspace is refused and nothing is made.
pub fn a_session_is_refused_for_a_workspace_the_person_is_not_a_member_of(
    store: &mut impl IdentityStore,
) {
    let (a, b) = (person(store, 1), person(store, 2));
    let wrong = NewSession::new(
        session_name(1),
        a.person.id.clone(),
        b.workspace.clone(),
        None,
    )
    .unwrap();
    assert_eq!(
        store.start_session(wrong, T0, &limits()),
        Err(IdentityError::NotAMember)
    );
    assert!(!alive(store, 1, T0));
    // The same name is still free for the right workspace.
    begin(store, &a, 1, T0);
    assert!(alive(store, 1, T0));
}

/// A person who is not there, or is disabled, has no session begun.
pub fn a_session_is_refused_for_an_unknown_or_a_disabled_person(store: &mut impl IdentityStore) {
    let who = person(store, 1);
    let nobody = NewSession::new(session_name(1), ids(9).person, ids(9).workspace, None).unwrap();
    assert_eq!(
        store.start_session(nobody, T0, &limits()),
        Err(IdentityError::UnknownPerson)
    );
    store.disable(&who.person.id, T0).unwrap();
    assert_eq!(
        store.start_session(new_session(&who, 2), T0 + 1, &limits()),
        Err(IdentityError::Disabled)
    );
    assert!(!alive(store, 1, T0 + 1) && !alive(store, 2, T0 + 1));
}

/// A name that exists is taken, whether its session is live or ended, and the first session is not changed.
pub fn a_session_name_that_exists_is_refused_even_when_it_has_ended(
    store: &mut impl IdentityStore,
) {
    let who = person(store, 1);
    let first = begin(store, &who, 1, T0);
    assert_eq!(
        store.start_session(new_session(&who, 1), T0 + 5, &limits()),
        Err(IdentityError::IdTaken)
    );
    assert_eq!(
        store.find_session(&session_name(1), T0 + 5, &limits()),
        Ok(Some(first))
    );
    assert_eq!(store.end_session(&session_name(1), T0 + 6), Ok(true));
    assert_eq!(
        store.start_session(new_session(&who, 1), T0 + 7, &limits()),
        Err(IdentityError::IdTaken)
    );
    assert!(!alive(store, 1, T0 + 7));
}

/// The idle limit is `>=`: a session unused for exactly the limit is over, one millisecond less is not.
pub fn the_idle_limit_is_reached_at_the_instant(store: &mut impl IdentityStore) {
    let who = person(store, 1);
    begin(store, &who, 1, T0);
    let idle = limits().idle_ms;
    assert!(alive(store, 1, T0 + idle - 1));
    assert!(!alive(store, 1, T0 + idle));
    assert!(!alive(store, 1, T0 + idle + 1));
    // A person's list says the same.
    let listed = |store: &mut dyn IdentityStore, at: u64| {
        store
            .sessions_of(&who.person.id, at, &limits())
            .unwrap()
            .len()
    };
    assert_eq!(listed(store, T0 + idle - 1), 1);
    assert_eq!(listed(store, T0 + idle), 0);
}

/// The absolute limit is `>=` and holds whatever the use: a session touched every hour is over at the instant it is a
/// day old, one millisecond earlier it is not.
pub fn the_absolute_limit_is_reached_at_the_instant_whatever_the_use(
    store: &mut impl IdentityStore,
) {
    let who = person(store, 1);
    begin(store, &who, 1, T0);
    for hour in 1..24 {
        store
            .touch_session(&session_name(1), T0 + hour * HOUR, &limits())
            .unwrap();
    }
    let absolute = limits().absolute_ms;
    assert!(alive(store, 1, T0 + absolute - 1));
    assert!(!alive(store, 1, T0 + absolute));
    // A touch at the instant does not bring it back, nor does one after it.
    store
        .touch_session(&session_name(1), T0 + absolute, &limits())
        .unwrap();
    assert!(!alive(store, 1, T0 + absolute));
    assert!(!alive(store, 1, T0 + absolute + 1));
}

/// A touch moves the time of the last use forward and never back, and what it moves forward lasts: the idle limit
/// counts from the new time.
pub fn touch_moves_the_last_use_forward_and_never_back(store: &mut impl IdentityStore) {
    let who = person(store, 1);
    begin(store, &who, 1, T0);
    let seen = |store: &dyn IdentityStore, at: u64| {
        store
            .find_session(&session_name(1), at, &limits())
            .unwrap()
            .map(|s| s.last_seen_ms)
    };
    store
        .touch_session(&session_name(1), T0 + 1_000, &limits())
        .unwrap();
    assert_eq!(seen(store, T0 + 1_000), Some(T0 + 1_000));
    // An older write that arrives late changes nothing.
    store
        .touch_session(&session_name(1), T0 + 500, &limits())
        .unwrap();
    assert_eq!(seen(store, T0 + 1_000), Some(T0 + 1_000));
    store
        .touch_session(&session_name(1), T0 + 7 * HOUR, &limits())
        .unwrap();
    assert_eq!(seen(store, T0 + 14 * HOUR), Some(T0 + 7 * HOUR));
    assert_eq!(seen(store, T0 + 15 * HOUR), None);
    // A touch of a session that is not there is no error.
    assert_eq!(store.touch_session(&session_name(9), T0, &limits()), Ok(()));
}

/// A late write never brings a session back: a touch of an ended session or of one past its limit leaves it as it was.
pub fn touch_never_brings_an_ended_or_expired_session_back(store: &mut impl IdentityStore) {
    let who = person(store, 1);
    begin(store, &who, 1, T0);
    begin(store, &who, 2, T0);
    store.end_session(&session_name(1), T0 + 10).unwrap();
    store
        .touch_session(&session_name(1), T0 + 20, &limits())
        .unwrap();
    assert!(!alive(store, 1, T0 + 20));
    // Past the idle limit a touch is dropped, so the time of the last use stays where it was.
    let idle = limits().idle_ms;
    store
        .touch_session(&session_name(2), T0 + idle, &limits())
        .unwrap();
    assert!(!alive(store, 2, T0 + idle));
    let before = store
        .find_session(&session_name(2), T0 + 1, &limits())
        .unwrap()
        .expect("still the session of the first moments");
    assert_eq!(before.last_seen_ms, T0);
}

/// The eleventh live session of a person ends the oldest, names it, and the ten that are left are listed oldest first.
pub fn the_eleventh_session_ends_the_oldest(store: &mut impl IdentityStore) {
    let who = person(store, 1);
    for n in 1..=10 {
        let started = store
            .start_session(new_session(&who, n), T0 + u64::from(n), &limits())
            .unwrap();
        assert!(started.evicted.is_empty());
    }
    let eleventh = store
        .start_session(new_session(&who, 11), T0 + 11, &limits())
        .unwrap();
    assert_eq!(eleventh.evicted, vec![session_name(1)]);
    assert!(!alive(store, 1, T0 + 11));
    let names: Vec<SessionName> = store
        .sessions_of(&who.person.id, T0 + 11, &limits())
        .unwrap()
        .into_iter()
        .map(|s| s.name)
        .collect();
    assert_eq!(names, (2..=11).map(session_name).collect::<Vec<_>>());
    // The twelfth ends the next oldest.
    let twelfth = store
        .start_session(new_session(&who, 12), T0 + 12, &limits())
        .unwrap();
    assert_eq!(twelfth.evicted, vec![session_name(2)]);
}

/// The oldest is the one that began first, not the one used least recently: using the first does not save it.
pub fn the_oldest_is_by_the_time_it_began_not_by_its_use(store: &mut impl IdentityStore) {
    let who = person(store, 1);
    for n in 1..=10 {
        begin(store, &who, n, T0 + u64::from(n));
    }
    store
        .touch_session(&session_name(1), T0 + MINUTE, &limits())
        .unwrap();
    let eleventh = store
        .start_session(new_session(&who, 11), T0 + MINUTE, &limits())
        .unwrap();
    assert_eq!(eleventh.evicted, vec![session_name(1)]);
}

/// Sessions that began in one millisecond end in the order they began.
pub fn sessions_that_begin_in_one_millisecond_end_in_the_order_they_began(
    store: &mut impl IdentityStore,
) {
    let who = person(store, 1);
    for n in 1..=10 {
        begin(store, &who, n, T0);
    }
    let eleventh = store
        .start_session(new_session(&who, 11), T0, &limits())
        .unwrap();
    assert_eq!(eleventh.evicted, vec![session_name(1)]);
    let twelfth = store
        .start_session(new_session(&who, 12), T0, &limits())
        .unwrap();
    assert_eq!(twelfth.evicted, vec![session_name(2)]);
}

/// A session that is over its limits does not count toward the ten, so nothing live is ended to make room for one.
pub fn sessions_that_are_over_their_limits_do_not_count_toward_the_ten(
    store: &mut impl IdentityStore,
) {
    let who = person(store, 1);
    begin(store, &who, 1, T0);
    for n in 2..=10 {
        begin(store, &who, n, T0 + 5 * HOUR);
    }
    // At eight hours the first is idle for the limit and the nine are not.
    let now = T0 + limits().idle_ms;
    let started = store
        .start_session(new_session(&who, 11), now, &limits())
        .unwrap();
    assert!(started.evicted.is_empty());
    let listed = store.sessions_of(&who.person.id, now, &limits()).unwrap();
    assert_eq!(listed.len(), 10);
    assert!(listed.iter().all(|s| s.name != session_name(1)));
}

/// The ten are counted for each person: another person's sessions neither count nor end.
pub fn the_ten_are_counted_for_each_person(store: &mut impl IdentityStore) {
    let (a, b) = (person(store, 1), person(store, 2));
    for n in 1..=10 {
        begin(store, &a, n, T0);
        begin(store, &b, 100 + n, T0);
    }
    let started = store
        .start_session(new_session(&a, 11), T0 + 1, &limits())
        .unwrap();
    assert_eq!(started.evicted, vec![session_name(1)]);
    assert_eq!(
        store
            .sessions_of(&b.person.id, T0 + 1, &limits())
            .unwrap()
            .len(),
        10
    );
}

/// A time ahead of the clock by the leeway is a live session and one millisecond more is not: a row from a clock that
/// went back must not keep a session for ever.
pub fn a_session_that_began_ahead_of_the_clock_is_live_only_within_the_skew(
    store: &mut impl IdentityStore,
) {
    let who = person(store, 1);
    begin(store, &who, 1, T0 + MINUTE);
    begin(store, &who, 2, T0 + MINUTE + 1);
    assert!(alive(store, 1, T0));
    assert!(!alive(store, 2, T0));
    assert!(alive(store, 2, T0 + 1));
    // A touch cannot pull a session back before it began: the later time stays.
    store
        .touch_session(&session_name(1), T0, &limits())
        .unwrap();
    let kept = store.find_session(&session_name(1), T0, &limits()).unwrap();
    assert_eq!(kept.map(|s| s.last_seen_ms), Some(T0 + MINUTE));
}

/// Sessions that began ahead of the clock hold their slots: a clock that stepped back and then forward again must not
/// bring a person over ten, so the eleventh session ends the oldest of them although none can be found yet.
pub fn sessions_that_began_ahead_of_the_clock_still_hold_a_slot_of_the_ten(
    store: &mut impl IdentityStore,
) {
    let who = person(store, 1);
    for n in 1..=10 {
        begin(store, &who, n, T0 + HOUR + u64::from(n));
    }
    assert!(!alive(store, 1, T0));
    let eleventh = store
        .start_session(new_session(&who, 11), T0, &limits())
        .unwrap();
    assert_eq!(eleventh.evicted, vec![session_name(1)]);
    // When the clock has caught up there are ten, not eleven.
    let later = T0 + HOUR + 20;
    let listed = store.sessions_of(&who.person.id, later, &limits()).unwrap();
    assert_eq!(listed.len(), 10);
    assert!(listed.iter().all(|s| s.name != session_name(1)));
}
