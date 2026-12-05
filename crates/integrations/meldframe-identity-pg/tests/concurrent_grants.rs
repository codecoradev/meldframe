//! Grants that are asked for, approved, revoked and allowed again at once, each call from its own thread on its own
//! handle of one database: the 20 live grants of a person, the 100 of a workspace that several people share, one live
//! grant for each person and client, and the acts that race (approve against allow again, revoke against allow again, a
//! provider's answer against allow again, disabling against a token). A caller that loses a race gets the answer the
//! memory adapter would give it, never `Unavailable`. The people, the sessions and the logins are `concurrent.rs`.
//!
//! The threads are released together by a barrier, and what each case asserts is an invariant that holds for every
//! interleaving.

mod pg_common;

use meldframe_identity::{
    Admission, GrantId, GrantState, IdentityError, IdentityStore, IdpRevoke, RevokeAnswer, TierCap,
};
use pg_common::build::*;
use pg_common::{Scratch, fresh, race};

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
fn the_grant_cap_of_a_person_holds_when_tokens_of_new_clients_arrive_at_once() {
    scratch!(s);
    let who = person(&mut s, 1);
    for n in 1..=19u8 {
        let c = format!("https://agent.example/client-{n}");
        s.admit_token(&claim(&who, &c, T0), &ticket(n), T0).unwrap();
    }
    let results = race(&s, 8, |i, mut store| {
        let c = format!("https://agent.example/late-{i}");
        store
            .admit_token(&claim(&who, &c, T0), &ticket(100 + i as u8), T0)
            .unwrap()
    });
    let created = results
        .iter()
        .filter(|a| matches!(a, Admission::Pending { created: true, .. }))
        .count();
    let limited = results
        .iter()
        .filter(|a| matches!(a, Admission::Limit))
        .count();
    assert_eq!((created, limited), (1, 7), "{results:?}");
    assert_eq!(
        s.sql()
            .number("select count(*) from agent_grants where state in ('pending', 'active')"),
        20
    );
}

#[test]
fn simultaneous_tokens_of_one_new_client_make_one_pending_grant() {
    scratch!(s);
    let who = person(&mut s, 1);
    let results = race(&s, 8, |i, mut store| {
        store
            .admit_token(
                &claim(&who, "https://agent.example/c", T0),
                &ticket(i as u8 + 1),
                T0,
            )
            .expect("the loser reads the winner's grant; the unique index is never the answer")
    });
    let created = results
        .iter()
        .filter(|a| matches!(a, Admission::Pending { created: true, .. }))
        .count();
    let found = results
        .iter()
        .filter(|a| matches!(a, Admission::Pending { created: false, .. }))
        .count();
    assert_eq!((created, found), (1, 7));
    assert_eq!(s.grants_of(&who.person.id).unwrap().len(), 1);
}

/// A pair with a revoked and confirmed grant A and a pending grant B made by a token issued after the confirmation.
fn pair_with_pending(
    s: &mut Scratch,
    n: u8,
) -> (meldframe_identity::SignedIn, GrantId, GrantId, u64) {
    let who = person(s, n);
    let c = "https://agent.example/pair";
    let a = s.admit_token(&claim(&who, c, T0), &ticket(n), T0).unwrap();
    let Admission::Pending { grant: a, .. } = a else {
        panic!("{a:?}")
    };
    s.approve_grant(&who.person.id, &a.id, TierCap::read_only(), T0 + 1)
        .unwrap();
    s.revoke_grant(&who.person.id, &a.id, T0 + 1_000).unwrap();
    s.record_revoke(&a.id, RevokeAnswer::Confirmed, T0 + 2_000)
        .unwrap();
    let later = T0 + 2_000 + 5 * MINUTE;
    let b = s
        .admit_token(&claim(&who, c, later), &ticket(n.wrapping_add(100)), later)
        .unwrap();
    let Admission::Pending {
        grant: b,
        created: true,
    } = b
    else {
        panic!("{b:?}")
    };
    (who, a.id, b.id, later)
}

#[test]
fn approving_a_pending_grant_and_allowing_the_pair_again_at_once_activate_it_once() {
    scratch!(s);
    for round in 1..=10u8 {
        let (who, a, b, later) = pair_with_pending(&mut s, round);
        let results = race(&s, 2, |i, mut store| {
            if i == 0 {
                store.approve_grant(&who.person.id, &b, TierCap::read_only(), later + 10)
            } else {
                store.allow_again(
                    &who.person.id,
                    &a,
                    TierCap::read_only(),
                    &ticket(200),
                    later + 10,
                )
            }
        });
        let ok = results.iter().filter(|r| r.is_ok()).count();
        let wrong = results
            .iter()
            .filter(|r| matches!(r, Err(IdentityError::WrongState(GrantState::Active))))
            .count();
        assert_eq!((ok, wrong), (1, 1), "round {round}: {results:?}");
        let rows = s.grants_of(&who.person.id).unwrap();
        let live: Vec<_> = rows.iter().filter(|g| g.state.is_live()).collect();
        assert_eq!(live.len(), 1, "one live grant for the pair");
        assert_eq!(
            (live[0].id.clone(), live[0].state),
            (b.clone(), GrantState::Active)
        );
        assert_eq!(rows.len(), 2, "no third row was made");
    }
}

#[test]
fn a_revoke_and_an_allow_again_at_once_leave_one_live_grant_at_most() {
    scratch!(s);
    for round in 1..=20u8 {
        let who = person(&mut s, round);
        let c = "https://agent.example/rev";
        let Admission::Pending { grant: a, .. } = s
            .admit_token(&claim(&who, c, T0), &ticket(round), T0)
            .unwrap()
        else {
            panic!("pending")
        };
        s.approve_grant(&who.person.id, &a.id, TierCap::read_only(), T0 + 1)
            .unwrap();
        let results = race(&s, 2, |i, mut store| {
            if i == 0 {
                store
                    .revoke_grant(&who.person.id, &a.id, T0 + 5_000)
                    .map(|_| ())
            } else {
                store
                    .allow_again(
                        &who.person.id,
                        &a.id,
                        TierCap::read_only(),
                        &ticket(150 + round),
                        T0 + 5_000,
                    )
                    .map(|_| ())
            }
        });
        assert!(results[0].is_ok(), "the revoke always lands: {results:?}");
        match &results[1] {
            // The revoke ran first: the pair got a new active grant and the old call was cancelled.
            Ok(()) => {
                let old = s.grant(&a.id).unwrap().unwrap();
                assert_eq!(old.idp_revoke, IdpRevoke::Cancelled, "round {round}");
                assert_eq!(
                    s.grants_of(&who.person.id)
                        .unwrap()
                        .iter()
                        .filter(|g| g.state.is_live())
                        .count(),
                    1
                );
            }
            // The allow ran first and found the grant still active: nothing was made.
            Err(IdentityError::WrongState(GrantState::Active)) => {
                let old = s.grant(&a.id).unwrap().unwrap();
                assert_eq!(old.idp_revoke, IdpRevoke::Queued, "round {round}");
                assert_eq!(s.grants_of(&who.person.id).unwrap().len(), 1);
            }
            other => panic!("round {round}: {other:?}"),
        }
    }
}

#[test]
fn an_answer_and_an_allow_again_at_once_never_leave_the_call_queued() {
    scratch!(s);
    for round in 1..=20u8 {
        let who = person(&mut s, round);
        let c = "https://agent.example/ans";
        let Admission::Pending { grant: a, .. } = s
            .admit_token(&claim(&who, c, T0), &ticket(round), T0)
            .unwrap()
        else {
            panic!("pending")
        };
        s.approve_grant(&who.person.id, &a.id, TierCap::read_only(), T0 + 1)
            .unwrap();
        s.revoke_grant(&who.person.id, &a.id, T0 + 1_000).unwrap();
        let results = race(&s, 2, |i, mut store| {
            if i == 0 {
                store
                    .record_revoke(&a.id, RevokeAnswer::Confirmed, T0 + 9_000)
                    .map(|_| ())
            } else {
                store
                    .allow_again(
                        &who.person.id,
                        &a.id,
                        TierCap::read_only(),
                        &ticket(150 + round),
                        T0 + 9_000,
                    )
                    .map(|_| ())
            }
        });
        assert!(
            results.iter().all(Result::is_ok),
            "round {round}: {results:?}"
        );
        let old = s.grant(&a.id).unwrap().unwrap();
        match old.idp_revoke {
            // The answer came first: the confirmation stays, and the new grant is bound by it or by the act.
            IdpRevoke::Confirmed => assert_eq!(old.confirmed_ms, Some(T0 + 9_000)),
            // The act came first: the late answer was dropped and the call stays cancelled.
            IdpRevoke::Cancelled => assert_eq!(old.confirmed_ms, None),
            other => panic!("round {round}: the call is {other:?}"),
        }
        let live: Vec<_> = s
            .grants_of(&who.person.id)
            .unwrap()
            .into_iter()
            .filter(|g| g.state.is_live())
            .collect();
        assert_eq!(live.len(), 1);
        assert_eq!(live[0].state, GrantState::Active);
    }
}

#[test]
fn disabling_and_admitting_tokens_at_once_leave_no_live_grant() {
    scratch!(s);
    for round in 1..=6u8 {
        let who = person(&mut s, round);
        let results = race(&s, 7, |i, mut store| {
            if i == 0 {
                store.disable(&who.person.id, T0 + 50).map(|_| None)
            } else {
                let c = format!("https://agent.example/d{i}");
                store
                    .admit_token(&claim(&who, &c, T0), &ticket(round * 10 + i as u8), T0 + 10)
                    .map(Some)
            }
        });
        assert!(
            results.iter().all(Result::is_ok),
            "round {round}: {results:?}"
        );
        assert_eq!(
            s.sql().number(&format!(
                "select count(*) from agent_grants where person_id = '{}' and state in ('pending', 'active')",
                who.person.id.as_str()
            )),
            0,
            "round {round}: a pending grant made after the disable would be live"
        );
    }
}

/// Six people who share one workspace (the table allows it; the adapter always makes a workspace for each person, so
/// the sharing is set up by hand) hold 98 of the 100 grants a workspace may have. Six tokens of new clients, one from
/// each person, race for the two places that are left. Each person's own lock is a different lock, so only the lock of
/// the workspace can keep the count at 100.
#[test]
fn the_grant_cap_of_a_workspace_holds_when_people_who_share_it_ask_at_once() {
    for round in 0..6u8 {
        scratch!(s);
        let people: Vec<_> = (1..=6u8).map(|n| person(&mut s, n)).collect();
        let shared = people[0].workspace.clone();
        for who in &people[1..] {
            s.sql()
                .exec(&format!(
                    "update memberships set workspace_id = '{}' where person_id = '{}'",
                    shared.as_str(),
                    who.person.id.as_str()
                ))
                .unwrap();
        }
        // 19 each for the first five and three for the last: 98 live grants in the one workspace.
        let mut next = 1u8;
        for (i, who) in people.iter().enumerate() {
            let wanted = if i < 5 { 19 } else { 3 };
            for k in 0..wanted {
                let c = format!("https://agent.example/p{i}-{k}");
                let a = s
                    .admit_token(&claim(who, &c, T0), &ticket(next), T0)
                    .unwrap();
                assert!(
                    matches!(a, Admission::Pending { created: true, .. }),
                    "{a:?}"
                );
                next += 1;
            }
        }
        let count = "select count(*) from agent_grants where state in ('pending', 'active')";
        assert_eq!(s.sql().number(count), 98);
        let results = race(&s, 6, |i, mut store| {
            let c = format!("https://agent.example/late-{round}-{i}");
            store
                .admit_token(&claim(&people[i], &c, T0), &ticket(200 + i as u8), T0)
                .unwrap()
        });
        let created = results
            .iter()
            .filter(|a| matches!(a, Admission::Pending { created: true, .. }))
            .count();
        let limited = results
            .iter()
            .filter(|a| matches!(a, Admission::Limit))
            .count();
        assert_eq!((created, limited), (2, 4), "round {round}: {results:?}");
        assert_eq!(s.sql().number(count), 100, "round {round}");
    }
}

/// The same workspace, and the other way in to the cap: allowing a revoked client again makes a live grant when the
/// pair has none, so it counts against the workspace too. Each of six people has one revoked grant, the workspace
/// holds 99 live ones, and the six allow again at once for the one place that is left.
#[test]
fn allowing_revoked_clients_again_at_once_keeps_a_shared_workspace_within_its_cap() {
    for round in 0..6u8 {
        scratch!(s);
        let people: Vec<_> = (1..=6u8).map(|n| person(&mut s, n)).collect();
        let shared = people[0].workspace.clone();
        for who in &people[1..] {
            s.sql()
                .exec(&format!(
                    "update memberships set workspace_id = '{}' where person_id = '{}'",
                    shared.as_str(),
                    who.person.id.as_str()
                ))
                .unwrap();
        }
        let mut next = 1u8;
        let mut revoked = Vec::new();
        for (i, who) in people.iter().enumerate() {
            let c = format!("https://agent.example/old-{i}");
            let Admission::Pending { grant, .. } = s
                .admit_token(&claim(who, &c, T0), &ticket(next), T0)
                .unwrap()
            else {
                panic!("pending")
            };
            next += 1;
            s.approve_grant(&who.person.id, &grant.id, TierCap::read_only(), T0 + 1)
                .unwrap();
            s.revoke_grant(&who.person.id, &grant.id, T0 + 2).unwrap();
            revoked.push(grant.id);
        }
        // 19 live each for the first five and four for the last: 99 live grants in the one workspace.
        for (i, who) in people.iter().enumerate() {
            let wanted = if i < 5 { 19 } else { 4 };
            for k in 0..wanted {
                let c = format!("https://agent.example/live-{i}-{k}");
                let a = s
                    .admit_token(&claim(who, &c, T0 + 3), &ticket(next), T0 + 3)
                    .unwrap();
                assert!(
                    matches!(a, Admission::Pending { created: true, .. }),
                    "{a:?}"
                );
                next += 1;
            }
        }
        let count = "select count(*) from agent_grants where state in ('pending', 'active')";
        assert_eq!(s.sql().number(count), 99);
        let results = race(&s, 6, |i, mut store| {
            store.allow_again(
                &people[i].person.id,
                &revoked[i],
                TierCap::read_only(),
                &ticket(200 + i as u8),
                T0 + 5,
            )
        });
        let allowed = results.iter().filter(|r| r.is_ok()).count();
        let limited = results
            .iter()
            .filter(|r| **r == Err(IdentityError::GrantLimit))
            .count();
        assert_eq!((allowed, limited), (1, 5), "round {round}: {results:?}");
        assert_eq!(s.sql().number(count), 100, "round {round}");
    }
}
