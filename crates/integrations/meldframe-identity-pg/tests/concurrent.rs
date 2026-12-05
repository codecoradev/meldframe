//! Calls that run at once, each from its own thread on its own handle of one database. Every cap and every ordering
//! the seam promises is asserted here by racing the calls, not by reading the code: the people cap, the ten sessions of
//! a person, the 1,000 live attempts, the refused sign-ins of a day, a login that is read once, and the acts that race
//! (disable against starting a session, a touch against an end). A caller that loses a race gets the answer the memory
//! adapter would give it, never `Unavailable`. The grants are `concurrent_grants.rs`.
//!
//! The threads are released together by a barrier; a case that depends on the interleaving is repeated, and what it
//! asserts is an invariant that holds for every interleaving.

mod pg_common;

use meldframe_identity::{IdentityError, IdentityStore, SessionName, SignIn, SignupPolicy};
use meldframe_identity_pg::{NewEvent, Recorded};
use pg_common::build::*;
use pg_common::{fresh, race};

fn skipped(name: &str) {
    eprintln!("SKIPPED {name}: the identity backend is not available");
}

macro_rules! scratch {
    ($name:ident) => {
        let Some(mut $name) = fresh() else {
            return skipped(module_path!());
        };
        let _ = &mut $name;
    };
}

#[test]
fn simultaneous_first_sign_ins_of_one_subject_make_one_person() {
    scratch!(s);
    for round in 0..5u8 {
        let who = format!("racer{round}");
        let results = race(&s, 8, |i, mut store| {
            let claim = SignIn::new(subject(&who), "Ada", ids(round * 10 + i as u8 + 1), OPEN);
            store.sign_in(claim)
        });
        let ok: Vec<_> = results
            .iter()
            .map(|r| r.as_ref().expect("no loser errors"))
            .collect();
        assert_eq!(
            ok.iter().filter(|r| r.created).count(),
            1,
            "one winner, round {round}"
        );
        assert!(
            ok.iter()
                .all(|r| r.person.id == ok[0].person.id && r.workspace == ok[0].workspace),
            "every caller gets the winner's person and workspace"
        );
    }
    let mut sql = s.sql();
    assert_eq!(sql.number("select count(*) from people"), 5);
    assert_eq!(sql.number("select count(*) from workspaces"), 5);
    assert_eq!(sql.number("select count(*) from memberships"), 5);
}

#[test]
fn the_people_cap_holds_when_first_sign_ins_run_at_once() {
    scratch!(s);
    let results = race(&s, 12, |i, mut store| {
        let policy = SignupPolicy::Open { max_people: 3 };
        store.sign_in(SignIn::new(
            subject(&format!("p{i}")),
            "Ada",
            ids(i as u8 + 1),
            policy,
        ))
    });
    let created = results
        .iter()
        .filter(|r| matches!(r, Ok(s) if s.created))
        .count();
    let full = results
        .iter()
        .filter(|r| matches!(r, Err(IdentityError::PeopleFull)))
        .count();
    assert_eq!((created, full), (3, 9), "{results:?}");
    assert_eq!(s.sql().number("select count(*) from people"), 3);
}

#[test]
fn simultaneous_session_starts_never_leave_a_person_over_ten() {
    scratch!(s);
    let who = person(&mut s, 1);
    let results = race(&s, 24, |i, mut store| {
        store.start_session(new_session(&who, 100 + i as u32), T0, &limits())
    });
    let started: Vec<_> = results
        .iter()
        .map(|r| r.as_ref().expect("every start is admitted"))
        .collect();
    let evicted: usize = started.iter().map(|r| r.evicted.len()).sum();
    assert_eq!(
        evicted, 14,
        "24 began and 10 stay: 14 were pushed out, each named once"
    );
    let mut sql = s.sql();
    assert_eq!(
        sql.number("select count(*) from sign_in_sessions where ended_at_ms is null"),
        10
    );
    assert_eq!(
        sql.number("select count(*) from sign_in_sessions where end_reason = 'evicted'"),
        14
    );
    let names: std::collections::HashSet<&SessionName> =
        started.iter().flat_map(|r| r.evicted.iter()).collect();
    assert_eq!(names.len(), 14, "no session is named as evicted twice");
    let live = s.sessions_of(&who.person.id, T0, &limits()).unwrap();
    assert_eq!(live.len(), 10);
}

#[test]
fn sign_ins_that_race_with_nine_sessions_in_place_make_exactly_ten() {
    scratch!(s);
    let who = person(&mut s, 1);
    for n in 0..9u32 {
        s.start_session(new_session(&who, n), T0 + u64::from(n), &limits())
            .unwrap();
    }
    let results = race(&s, 6, |i, mut store| {
        store.start_session(new_session(&who, 50 + i as u32), T0 + 100, &limits())
    });
    assert!(results.iter().all(Result::is_ok));
    assert_eq!(
        s.sql()
            .number("select count(*) from sign_in_sessions where ended_at_ms is null"),
        10
    );
}

#[test]
fn the_cap_of_live_attempts_holds_when_logins_begin_at_once() {
    scratch!(s);
    s.sql()
        .exec(&format!(
            "insert into login_attempts (name_hash, state, nonce, verifier, return_to, created_ms) \
             select encode(sha256(i::text::bytea), 'hex'), repeat('a', 43), repeat('b', 43), repeat('c', 43), '/', {T0} \
             from generate_series(1, 995) as i"
        ))
        .unwrap();
    let results = race(&s, 20, |i, mut store| {
        store.begin_login(&attempt_name(10_000 + i as u32), new_attempt(i as u32), T0)
    });
    let ok = results.iter().filter(|r| r.is_ok()).count();
    let full = results
        .iter()
        .filter(|r| matches!(r, Err(IdentityError::AttemptsFull)))
        .count();
    assert_eq!((ok, full), (5, 15), "{results:?}");
    assert_eq!(s.sql().number("select count(*) from login_attempts"), 1_000);
}

#[test]
fn a_login_is_read_once_when_callbacks_race() {
    scratch!(s);
    s.begin_login(&attempt_name(1), new_attempt(1), T0).unwrap();
    let results = race(&s, 12, |_, mut store| {
        store.take_login(&attempt_name(1)).unwrap()
    });
    assert_eq!(results.iter().filter(|r| r.is_some()).count(), 1);
    assert_eq!(s.sql().number("select count(*) from login_attempts"), 0);
}

#[test]
fn disabling_and_starting_sessions_at_once_leave_no_open_session() {
    scratch!(s);
    for round in 1..=8u8 {
        let who = person(&mut s, round);
        let results = race(&s, 10, |i, mut store| {
            if i == 0 {
                store.disable(&who.person.id, T0 + 50).map(|_| ())
            } else {
                store
                    .start_session(
                        new_session(&who, u32::from(round) * 100 + i as u32),
                        T0 + 10,
                        &limits(),
                    )
                    .map(|_| ())
            }
        });
        assert!(
            results[1..]
                .iter()
                .all(|r| matches!(r, Ok(()) | Err(IdentityError::Disabled))),
            "round {round}: {results:?}"
        );
        assert_eq!(
            s.sql().number(&format!(
                "select count(*) from sign_in_sessions where person_id = '{}' and ended_at_ms is null",
                who.person.id.as_str()
            )),
            0,
            "round {round}: a session that began after the disable would outlive it"
        );
    }
}

#[test]
fn a_touch_and_an_end_at_once_never_bring_the_session_back() {
    scratch!(s);
    let who = person(&mut s, 1);
    for n in 0..20u32 {
        s.start_session(new_session(&who, n), T0, &limits())
            .unwrap();
        let results = race(&s, 2, |i, mut store| {
            if i == 0 {
                store
                    .touch_session(&session_name(n), T0 + 1_000, &limits())
                    .map(|()| false)
            } else {
                store.end_session(&session_name(n), T0 + 500)
            }
        });
        assert!(results.iter().all(Result::is_ok), "{results:?}");
        assert!(
            s.find_session(&session_name(n), T0 + 1_000, &limits())
                .unwrap()
                .is_none(),
            "session {n}"
        );
    }
}

#[test]
fn refused_sign_ins_of_one_subject_are_one_row_and_the_day_cap_holds() {
    scratch!(s);
    let one = subject("flood");
    let results = race(&s, 10, |_, store| {
        store
            .record_event(&NewEvent::refused(&one, "signup_closed").unwrap(), T0)
            .unwrap()
    });
    assert_eq!(
        results.iter().filter(|r| **r == Recorded::Written).count(),
        1
    );
    assert_eq!(
        results
            .iter()
            .filter(|r| **r == Recorded::AlreadyToday)
            .count(),
        9
    );
    // 995 rows for the day are there, one of them the one above: five more may come and fifteen may not.
    s.sql()
        .exec(&format!(
            "insert into auth_events (kind, code, subject, at_ms) \
             select 'sign_in_refused', 'signup_closed', 'filler-' || i, {T0} from generate_series(1, 994) as i"
        ))
        .unwrap();
    let results = race(&s, 20, |i, store| {
        let who = subject(&format!("late-{i}"));
        store
            .record_event(&NewEvent::refused(&who, "signup_closed").unwrap(), T0 + 5)
            .unwrap()
    });
    assert_eq!(
        results.iter().filter(|r| **r == Recorded::Written).count(),
        5,
        "{results:?}"
    );
    assert_eq!(
        results.iter().filter(|r| **r == Recorded::DayFull).count(),
        15
    );
    assert_eq!(
        s.sql()
            .number("select count(*) from auth_events where kind = 'sign_in_refused'"),
        1_000
    );
    // The next UTC day starts again.
    let tomorrow = s
        .record_event(
            &NewEvent::refused(&subject("late-0"), "signup_closed").unwrap(),
            T0 + DAY,
        )
        .unwrap();
    assert_eq!(tomorrow, Recorded::Written);
}
