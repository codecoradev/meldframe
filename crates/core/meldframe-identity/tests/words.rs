//! The words a store writes, read back (ADR-0022, slice 8): every enum a column holds has `ALL` and a `parse` that
//! is the inverse of `as_str`, so an adapter reads a row by the same words it wrote it with, and a row with another
//! word is not understood and is never guessed. Also the rule of which sessions hold one of the ten slots.

// Under WASM these tests run through wasm-bindgen-test (`just wasm-test`), from the same source as the native run.
#[cfg(target_arch = "wasm32")]
use wasm_bindgen_test::wasm_bindgen_test as test;

use meldframe_auth::SessionLimits;
use meldframe_identity::{
    EndReason, Ended, GrantState, IdpRevoke, PersonId, RevokeReason, Session, SessionName,
    WorkspaceId, check_time,
};

#[test]
fn every_end_reason_parses_back_from_its_word_and_the_list_is_complete() {
    assert_eq!(EndReason::ALL.len(), 5);
    for reason in EndReason::ALL {
        assert_eq!(EndReason::parse(reason.as_str()), Some(reason));
        // No wildcard: a new variant stops compiling here, and so reminds whoever adds it to extend `ALL`.
        match reason {
            EndReason::SignedOut
            | EndReason::SignedOutEverywhere
            | EndReason::BackChannel
            | EndReason::Evicted
            | EndReason::PersonDisabled => (),
        }
    }
}

#[test]
fn every_grant_state_parses_back_and_the_list_is_complete() {
    assert_eq!(GrantState::ALL.len(), 3);
    for state in GrantState::ALL {
        assert_eq!(GrantState::parse(state.as_str()), Some(state));
        match state {
            GrantState::Pending | GrantState::Active | GrantState::Revoked => (),
        }
    }
}

#[test]
fn every_revoke_reason_parses_back_and_the_list_is_complete() {
    assert_eq!(RevokeReason::ALL.len(), 3);
    for reason in RevokeReason::ALL {
        assert_eq!(RevokeReason::parse(reason.as_str()), Some(reason));
        match reason {
            RevokeReason::Revoked | RevokeReason::Denied | RevokeReason::PersonDisabled => (),
        }
    }
}

#[test]
fn every_idp_revoke_state_parses_back_and_the_list_is_complete() {
    assert_eq!(IdpRevoke::ALL.len(), 5);
    for state in IdpRevoke::ALL {
        assert_eq!(IdpRevoke::parse(state.as_str()), Some(state));
        match state {
            IdpRevoke::None
            | IdpRevoke::Queued
            | IdpRevoke::Confirmed
            | IdpRevoke::Failed
            | IdpRevoke::Cancelled => (),
        }
    }
}

#[test]
fn a_word_that_is_not_ours_parses_to_nothing_whatever_its_spelling() {
    for bad in [
        "",
        " ",
        "Pending",
        "PENDING",
        "pending ",
        " pending",
        "pend",
        "pending\0",
        "pending\u{200b}",
        "r\u{e9}voked",
        "signed-out",
        "none,queued",
        "queued;",
    ] {
        assert_eq!(GrantState::parse(bad), None, "{bad:?}");
        assert_eq!(RevokeReason::parse(bad), None, "{bad:?}");
        assert_eq!(IdpRevoke::parse(bad), None, "{bad:?}");
        assert_eq!(EndReason::parse(bad), None, "{bad:?}");
    }
    // A word of one enum is not a word of another unless both use it: `person_disabled` is a reason of two.
    assert_eq!(GrantState::parse("person_disabled"), None);
    assert_eq!(IdpRevoke::parse("revoked"), None);
    assert_eq!(
        RevokeReason::parse("person_disabled"),
        Some(RevokeReason::PersonDisabled)
    );
    assert_eq!(
        EndReason::parse("person_disabled"),
        Some(EndReason::PersonDisabled)
    );
}

#[test]
fn the_words_of_each_enum_are_distinct() {
    let mut ends: Vec<&str> = EndReason::ALL.iter().map(|r| r.as_str()).collect();
    ends.sort_unstable();
    ends.dedup();
    assert_eq!(ends.len(), EndReason::ALL.len());
    let mut idp: Vec<&str> = IdpRevoke::ALL.iter().map(|r| r.as_str()).collect();
    idp.sort_unstable();
    idp.dedup();
    assert_eq!(idp.len(), IdpRevoke::ALL.len());
}

fn session(created: u64, last_seen: u64, ended: Option<u64>) -> Session {
    Session {
        name: SessionName::of("cookie"),
        person: PersonId::from_entropy(&[1; 13]),
        workspace: WorkspaceId::from_entropy(&[2; 13]),
        idp_sid: None,
        created_ms: created,
        last_seen_ms: last_seen,
        ended: ended.map(|at_ms| Ended {
            at_ms,
            reason: EndReason::SignedOut,
        }),
    }
}

#[test]
fn a_session_holds_a_slot_until_a_limit_is_reached_and_never_after_it_ended() {
    let limits = SessionLimits {
        idle_ms: 1_000,
        absolute_ms: 10_000,
    };
    let s = session(100, 100, None);
    assert!(s.holds_slot(100, &limits));
    assert!(
        s.holds_slot(1_099, &limits),
        "one instant before the idle limit"
    );
    assert!(
        !s.holds_slot(1_100, &limits),
        "the idle limit is reached at >="
    );
    let used = session(100, 5_000, None);
    assert!(used.holds_slot(5_999, &limits));
    assert!(!used.holds_slot(6_000, &limits));
    let old = session(100, 10_000, None);
    assert!(old.holds_slot(10_099, &limits));
    assert!(
        !old.holds_slot(10_100, &limits),
        "the absolute limit is reached at >="
    );
    assert!(!session(100, 100, Some(150)).holds_slot(200, &limits));
}

#[test]
fn a_session_that_began_ahead_of_the_clock_holds_a_slot_although_it_is_not_live() {
    let limits = SessionLimits::default();
    let ahead = session(10_000_000 + 1, 10_000_000 + 1, None);
    let now = 10_000_000 - SessionLimits::SKEW_MS;
    assert!(
        !ahead.is_live(now, &limits),
        "beyond the skew it is no proof of life"
    );
    assert!(
        ahead.holds_slot(now, &limits),
        "it still holds one of the ten"
    );
    // A session that has ended holds nothing, ahead of the clock or not.
    let ended = session(10_000_000 + 1, 10_000_000 + 1, Some(10_000_000 + 1));
    assert!(!ended.holds_slot(now, &limits));
}

#[test]
fn a_live_session_always_holds_a_slot() {
    let limits = SessionLimits {
        idle_ms: 500,
        absolute_ms: 2_000,
    };
    for created in [0u64, 1, 100, 999] {
        for last_seen in [created, created + 1, created + 450] {
            for now in [0u64, 1, 50, 100, 400, 499, 500, 600, 1_000, 2_000, 2_500] {
                let s = session(created, last_seen, None);
                if s.is_live(now, &limits) {
                    assert!(s.holds_slot(now, &limits), "{created} {last_seen} {now}");
                }
            }
        }
    }
}

#[test]
fn a_new_pending_grant_is_read_only_with_no_history_and_the_label_of_its_ticket() {
    use meldframe_identity::{
        ClientId, Grant, GrantId, GrantState, GrantTicket, IdpRevoke, TierCap,
    };
    let client = ClientId::new("https://agent.example/client.json").unwrap();
    let person = PersonId::from_entropy(&[1; 13]);
    let workspace = WorkspaceId::from_entropy(&[2; 13]);
    let id = GrantId::from_entropy(&[3; 13]);
    let named = GrantTicket {
        id: id.clone(),
        name: Some("Claude\u{200b} Code".to_owned()),
    };
    let g = Grant::new_pending(&named, &client, &person, workspace.clone(), Some(7), 1_000);
    assert_eq!(
        (
            g.id.clone(),
            g.person.clone(),
            g.workspace.clone(),
            g.state,
            g.cap
        ),
        (
            id.clone(),
            person.clone(),
            workspace.clone(),
            GrantState::Pending,
            TierCap::read_only()
        )
    );
    assert_eq!(g.label, "Claude Code", "the name is made safe");
    assert_eq!((g.created_ms, g.not_before_ms), (1_000, Some(7)));
    assert_eq!(
        (
            g.last_used_ms,
            g.revoked_ms,
            g.revoke_reason,
            g.confirmed_ms,
            g.next_attempt_ms
        ),
        (None, None, None, None, None)
    );
    assert_eq!((g.idp_revoke, g.attempts), (IdpRevoke::None, 0));
    // No name: the start of the client id.
    let unnamed = GrantTicket { id, name: None };
    let g = Grant::new_pending(&unnamed, &client, &person, workspace, None, 5);
    assert_eq!(g.label, "https://agent.example/client.jso");
    assert_eq!(g.not_before_ms, None);
}

#[test]
fn check_time_refuses_what_a_database_cannot_store() {
    assert_eq!(check_time(0), Ok(0));
    assert_eq!(check_time(i64::MAX as u64), Ok(i64::MAX as u64));
    assert!(check_time(i64::MAX as u64 + 1).is_err());
    assert!(check_time(u64::MAX).is_err());
}
