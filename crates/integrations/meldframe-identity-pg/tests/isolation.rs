//! Who can see and change what: two schemas, two people and their workspaces do not reach each other, and every time
//! the adapter writes is the time of the call and never the database's clock.

mod pg_common;

use meldframe_identity::{
    Admission, GrantState, IdentityError, IdentityStore, RevokeAnswer, TierCap,
};
use meldframe_identity_pg::{EventKind, NewEvent};
use pg_common::build::*;
use pg_common::fresh;

macro_rules! scratch {
    ($name:ident) => {
        let Some(mut $name) = fresh() else {
            eprintln!(
                "SKIPPED {}: the identity backend is not available",
                module_path!()
            );
            return;
        };
        let _ = &mut $name;
    };
}

#[test]
fn two_schemas_on_one_database_share_nothing_not_even_a_lock() {
    scratch!(a);
    scratch!(b);
    let in_a = person(&mut a, 1);
    // The same ids in the other schema are free: nothing of the first is there.
    assert_eq!(b.person(&in_a.person.id).unwrap(), None);
    let in_b = person(&mut b, 1);
    assert!(in_b.created);
    a.start_session(new_session(&in_a, 1), T0, &limits())
        .unwrap();
    assert!(
        b.find_session(&session_name(1), T0, &limits())
            .unwrap()
            .is_none()
    );
    // A transaction of one schema holding the person lock does not stop the other: both finish at once.
    let barrier = std::sync::Barrier::new(2);
    std::thread::scope(|s| {
        for (store, who) in [(a.handle(), &in_a), (b.handle(), &in_b)] {
            let barrier = &barrier;
            s.spawn(move || {
                let mut store = store;
                barrier.wait();
                for n in 10..30 {
                    store
                        .start_session(new_session(who, n), T0, &limits())
                        .unwrap();
                }
            });
        }
    });
    assert_eq!(a.sql().number("select count(*) from sign_in_sessions"), 21);
    assert_eq!(b.sql().number("select count(*) from sign_in_sessions"), 20);
}

#[test]
fn a_person_cannot_act_on_another_persons_grant_and_nothing_changes() {
    scratch!(s);
    let ada = person(&mut s, 1);
    let eve = person(&mut s, 2);
    let c = "https://agent.example/c";
    let Admission::Pending { grant, .. } =
        s.admit_token(&claim(&ada, c, T0), &ticket(1), T0).unwrap()
    else {
        panic!("pending")
    };
    let cap = TierCap::read_only();
    assert_eq!(
        s.approve_grant(&eve.person.id, &grant.id, cap, T0),
        Err(IdentityError::UnknownGrant)
    );
    assert_eq!(
        s.deny_grant(&eve.person.id, &grant.id, T0),
        Err(IdentityError::UnknownGrant)
    );
    assert_eq!(
        s.revoke_grant(&eve.person.id, &grant.id, T0),
        Err(IdentityError::UnknownGrant)
    );
    assert_eq!(
        s.allow_again(&eve.person.id, &grant.id, cap, &ticket(9), T0),
        Err(IdentityError::UnknownGrant)
    );
    assert_eq!(
        s.retry_revoke(&eve.person.id, &grant.id, T0),
        Err(IdentityError::UnknownGrant)
    );
    assert_eq!(
        s.grant(&grant.id).unwrap().unwrap().state,
        GrantState::Pending
    );
    assert!(s.grants_of(&eve.person.id).unwrap().is_empty());
    assert_eq!(s.grants_of(&ada.person.id).unwrap().len(), 1);
}

#[test]
fn the_caps_and_the_disable_of_one_person_do_not_reach_another() {
    scratch!(s);
    let ada = person(&mut s, 1);
    let eve = person(&mut s, 2);
    for n in 1..=20u8 {
        s.admit_token(
            &claim(&ada, &format!("https://agent.example/{n}"), T0),
            &ticket(n),
            T0,
        )
        .unwrap();
    }
    let over = s
        .admit_token(
            &claim(&ada, "https://agent.example/21", T0),
            &ticket(21),
            T0,
        )
        .unwrap();
    assert_eq!(over, Admission::Limit);
    let free = s
        .admit_token(&claim(&eve, "https://agent.example/1", T0), &ticket(50), T0)
        .unwrap();
    assert!(
        matches!(free, Admission::Pending { created: true, .. }),
        "Eve's twenty are her own: {free:?}"
    );
    s.start_session(new_session(&ada, 1), T0, &limits())
        .unwrap();
    s.start_session(new_session(&eve, 2), T0, &limits())
        .unwrap();
    let ended = s.disable(&ada.person.id, T0 + 1).unwrap();
    assert_eq!((ended.sessions.len(), ended.grants.len()), (1, 20));
    assert!(
        s.find_session(&session_name(2), T0 + 2, &limits())
            .unwrap()
            .is_some()
    );
    assert_eq!(
        s.grants_of(&eve.person.id).unwrap()[0].state,
        GrantState::Pending
    );
}

#[test]
fn a_session_is_in_its_own_workspace_and_no_row_is_made_for_another() {
    scratch!(s);
    let ada = person(&mut s, 1);
    let eve = person(&mut s, 2);
    let started = s
        .start_session(new_session(&ada, 1), T0, &limits())
        .unwrap();
    assert_eq!(started.session.workspace, ada.workspace);
    s.start_session(new_session(&eve, 2), T0, &limits())
        .unwrap();
    // Ada asking for Eve's workspace is refused, and nothing is written for it.
    let foreign = meldframe_identity::NewSession::new(
        session_name(3),
        ada.person.id.clone(),
        eve.workspace.clone(),
        None,
    )
    .unwrap();
    assert_eq!(
        s.start_session(foreign, T0, &limits()),
        Err(IdentityError::NotAMember)
    );
    assert_eq!(
        s.sessions_of(&ada.person.id, T0, &limits()).unwrap().len(),
        1
    );
    assert_eq!(
        s.sessions_of(&eve.person.id, T0, &limits()).unwrap().len(),
        1
    );
    assert!(
        s.find_session(&session_name(3), T0, &limits())
            .unwrap()
            .is_none()
    );
    assert_eq!(s.end_sessions_of(&ada.person.id, T0 + 1).unwrap().len(), 1);
    assert!(
        s.find_session(&session_name(2), T0 + 1, &limits())
            .unwrap()
            .is_some()
    );
}

/// Every column that holds a time, over every table: the adapter wrote the times it was given and no other.
fn largest_time(s: &pg_common::Scratch) -> i64 {
    let mut sql = s.sql();
    let columns = [
        ("people", "disabled_at_ms"),
        ("sign_in_sessions", "created_ms"),
        ("sign_in_sessions", "last_seen_ms"),
        ("sign_in_sessions", "ended_at_ms"),
        ("login_attempts", "created_ms"),
        ("agent_grants", "created_ms"),
        ("agent_grants", "last_used_ms"),
        ("agent_grants", "revoked_ms"),
        ("agent_grants", "confirmed_ms"),
        ("agent_grants", "next_attempt_ms"),
        ("agent_grants", "not_before_ms"),
        ("backchannel_jti", "until_ms"),
        ("auth_events", "at_ms"),
    ];
    let mut largest = 0;
    for (table, column) in columns {
        largest =
            largest.max(sql.number(&format!("select coalesce(max({column}), 0) from {table}")));
    }
    largest
}

#[test]
fn every_time_the_adapter_writes_is_the_time_of_the_call() {
    scratch!(s);
    // Times of the first days of 1970, a long way from any clock a database has: a row stamped by `now()` stands out.
    let ada = person(&mut s, 1);
    s.start_session(new_session(&ada, 1), 5, &limits()).unwrap();
    s.touch_session(&session_name(1), 6, &limits()).unwrap();
    s.begin_login(&attempt_name(1), new_attempt(1), 7).unwrap();
    let c = "https://agent.example/c";
    let Admission::Pending { grant, .. } =
        s.admit_token(&claim(&ada, c, 8), &ticket(1), 8).unwrap()
    else {
        panic!("pending")
    };
    s.approve_grant(&ada.person.id, &grant.id, TierCap::read_only(), 9)
        .unwrap();
    s.admit_token(&claim(&ada, c, 10), &ticket(2), 10).unwrap();
    s.revoke_grant(&ada.person.id, &grant.id, 11).unwrap();
    s.record_revoke(&grant.id, RevokeAnswer::NotConfirmed, 12)
        .unwrap();
    s.record_revoke(&grant.id, RevokeAnswer::Confirmed, 13)
        .unwrap();
    s.remember_jti(ISSUER, "j", 14, 1).unwrap();
    s.record_event(&NewEvent::new(EventKind::SignIn, "ok").unwrap(), 15)
        .unwrap();
    s.end_session(&session_name(1), 16).unwrap();
    let eve = person(&mut s, 2);
    s.disable(&eve.person.id, 17).unwrap();
    assert!(
        largest_time(&s) <= 17,
        "a column holds a time that no call passed: {}",
        largest_time(&s)
    );
    let g = s.grant(&grant.id).unwrap().unwrap();
    assert_eq!(
        (g.created_ms, g.revoked_ms, g.confirmed_ms, g.attempts),
        (8, Some(11), Some(13), 2)
    );
    let session = s.sql().number("select created_ms from sign_in_sessions");
    assert_eq!(session, 5);
    assert_eq!(
        s.person(&eve.person.id).unwrap().unwrap().disabled_at_ms,
        Some(17)
    );
}

#[test]
fn the_largest_storable_time_round_trips_through_every_table() {
    scratch!(s);
    let max = i64::MAX as u64;
    let ada = person(&mut s, 1);
    s.start_session(new_session(&ada, 1), max, &limits())
        .unwrap();
    s.begin_login(&attempt_name(1), new_attempt(1), max)
        .unwrap();
    s.admit_token(
        &claim(&ada, "https://agent.example/c", max),
        &ticket(1),
        max,
    )
    .unwrap();
    s.record_event(&NewEvent::new(EventKind::SignIn, "ok").unwrap(), max)
        .unwrap();
    s.disable(&ada.person.id, max).unwrap();
    assert_eq!(largest_time(&s), i64::MAX);
    assert_eq!(
        s.person(&ada.person.id).unwrap().unwrap().disabled_at_ms,
        Some(max)
    );
    assert_eq!(
        s.record_event(&NewEvent::new(EventKind::SignIn, "ok").unwrap(), max + 1),
        Err(IdentityError::BadTime)
    );
}
