//! The pure rules of grants (ADR-0022): the bound and its leeway, the verdict of a token against the rows of a pair, the
//! bound a later grant inherits, the backoff and the caps. No store: these are the rules both adapters call.

// Under WASM these tests run through wasm-bindgen-test (`just wasm-test`), from the same source as the native run.
#[cfg(target_arch = "wasm32")]
use wasm_bindgen_test::wasm_bindgen_test as test;

use meldframe_identity::{
    ClientId, Grant, GrantId, GrantState, IdpRevoke, LAST_USED_EVERY_MS, LEEWAY_MS,
    MAX_GRANTS_PER_PERSON, MAX_GRANTS_PER_WORKSPACE, PersonId, REVOKE_BACKOFF_MS,
    REVOKE_GIVE_UP_MS, TierCap, Verdict, WorkspaceId, allow_again_bound, approval_bound, held_back,
    judge, last_used_due, next_retry, pair_bound, slot_free,
};

fn grant(n: u8, state: GrantState) -> Grant {
    Grant {
        id: GrantId::from_entropy(&[n; 13]),
        person: PersonId::from_entropy(&[1; 13]),
        workspace: WorkspaceId::from_entropy(&[1; 13]),
        client: ClientId::new("client-a").unwrap(),
        label: "client-a".to_owned(),
        state,
        cap: TierCap::read_only(),
        created_ms: 0,
        last_used_ms: None,
        revoked_ms: None,
        revoke_reason: None,
        confirmed_ms: None,
        idp_revoke: IdpRevoke::None,
        attempts: 0,
        next_attempt_ms: None,
        not_before_ms: None,
    }
}

fn confirmed(n: u8, at: u64) -> Grant {
    Grant {
        confirmed_ms: Some(at),
        idp_revoke: IdpRevoke::Confirmed,
        revoked_ms: Some(at.saturating_sub(10)),
        ..grant(n, GrantState::Revoked)
    }
}

fn unconfirmed(n: u8) -> Grant {
    Grant {
        idp_revoke: IdpRevoke::Queued,
        revoked_ms: Some(1_000),
        ..grant(n, GrantState::Revoked)
    }
}

fn bounded(n: u8, state: GrantState, not_before: u64) -> Grant {
    Grant {
        not_before_ms: Some(not_before),
        ..grant(n, state)
    }
}

#[test]
fn a_token_is_held_back_at_and_before_the_bound_plus_the_leeway() {
    assert_eq!(LEEWAY_MS, 60_000);
    assert!(!held_back(None, 0));
    assert!(!held_back(None, u64::MAX));
    let bound = 1_000_000;
    assert!(held_back(Some(bound), 0));
    assert!(held_back(Some(bound), bound));
    assert!(held_back(Some(bound), bound + LEEWAY_MS - 1));
    assert!(held_back(Some(bound), bound + LEEWAY_MS));
    assert!(!held_back(Some(bound), bound + LEEWAY_MS + 1));
    // A bound at the top of the range does not wrap around and let an old token in.
    assert!(held_back(Some(u64::MAX), 5));
    assert!(held_back(Some(u64::MAX - 1), u64::MAX));
    assert!(held_back(Some(0), 0));
    assert!(!held_back(Some(0), LEEWAY_MS + 1));
}

#[test]
fn the_bound_of_a_pair_is_the_largest_confirmation_or_bound_of_its_rows() {
    assert_eq!(pair_bound(&[]), None);
    assert_eq!(pair_bound(&[grant(1, GrantState::Pending)]), None);
    assert_eq!(pair_bound(&[confirmed(1, 500)]), Some(500));
    assert_eq!(
        pair_bound(&[confirmed(1, 500), confirmed(2, 900), confirmed(3, 700)]),
        Some(900)
    );
    assert_eq!(
        pair_bound(&[bounded(1, GrantState::Active, 800), confirmed(2, 500)]),
        Some(800)
    );
    assert_eq!(
        pair_bound(&[confirmed(1, 500), bounded(2, GrantState::Revoked, 400)]),
        Some(500)
    );
    // Zero is a bound, not the lack of one.
    assert_eq!(pair_bound(&[confirmed(1, 0)]), Some(0));
}

#[test]
fn no_rows_make_a_new_grant_with_no_bound() {
    assert_eq!(
        judge(&[], 0),
        Verdict::New {
            not_before_ms: None
        }
    );
    assert_eq!(
        judge(&[], u64::MAX),
        Verdict::New {
            not_before_ms: None
        }
    );
}

#[test]
fn a_live_pending_row_is_pending_for_a_token_later_than_its_bound() {
    let pend = grant(1, GrantState::Pending);
    assert_eq!(
        judge(std::slice::from_ref(&pend), 0),
        Verdict::Pending(&pend)
    );
    let rows = [
        confirmed(1, 1_000_000),
        bounded(2, GrantState::Pending, 1_000_000),
    ];
    assert_eq!(
        judge(&rows, 1_000_000 + LEEWAY_MS),
        Verdict::Refused(&rows[1])
    );
    assert_eq!(
        judge(&rows, 1_000_000 + LEEWAY_MS + 1),
        Verdict::Pending(&rows[1])
    );
}

#[test]
fn a_live_active_row_admits_a_token_later_than_its_bound_and_refuses_the_rest() {
    let act = grant(1, GrantState::Active);
    assert_eq!(judge(std::slice::from_ref(&act), 0), Verdict::Active(&act));
    let rows = [confirmed(1, 400), bounded(2, GrantState::Active, 1_000)];
    assert_eq!(judge(&rows, 0), Verdict::Refused(&rows[1]));
    assert_eq!(judge(&rows, 1_000 + LEEWAY_MS), Verdict::Refused(&rows[1]));
    assert_eq!(
        judge(&rows, 1_000 + LEEWAY_MS + 1),
        Verdict::Active(&rows[1])
    );
}

#[test]
fn the_bound_of_an_earlier_row_holds_a_token_back_whichever_row_is_newest() {
    // X, then Y after a re-consent, then B approved: B is newest and carries its own bound, yet the confirmation of A
    // alone would also hold X back.
    let a = confirmed(1, 5_000_000);
    let b = grant(2, GrantState::Active);
    let rows = [a, b];
    assert_eq!(judge(&rows, 4_000_000), Verdict::Refused(&rows[1]));
    assert_eq!(
        judge(&rows, 5_000_000 + LEEWAY_MS),
        Verdict::Refused(&rows[1])
    );
    assert_eq!(
        judge(&rows, 5_000_000 + LEEWAY_MS + 1),
        Verdict::Active(&rows[1])
    );
}

#[test]
fn a_revoked_newest_row_that_was_not_confirmed_denies_every_token_for_ever() {
    let rows = [unconfirmed(1)];
    for iat in [0, 1_000, 1_001, 1_000_000, u64::MAX] {
        assert_eq!(judge(&rows, iat), Verdict::Refused(&rows[0]), "iat {iat}");
    }
    // Several revoked rows and none confirmed: still denied, by the newest.
    let rows = [unconfirmed(1), unconfirmed(2)];
    assert_eq!(judge(&rows, u64::MAX), Verdict::Refused(&rows[1]));
}

#[test]
fn a_confirmed_newest_row_refuses_up_to_the_leeway_and_then_makes_a_new_grant() {
    let rows = [confirmed(1, 2_000_000)];
    assert_eq!(
        judge(&rows, 2_000_000 + LEEWAY_MS),
        Verdict::Refused(&rows[0])
    );
    assert_eq!(
        judge(&rows, 2_000_000 + LEEWAY_MS + 1),
        Verdict::New {
            not_before_ms: Some(2_000_000)
        }
    );
    // The new grant inherits the largest bound of the pair, not the newest row's.
    let rows = [confirmed(1, 9_000_000), confirmed(2, 3_000_000)];
    assert_eq!(judge(&rows, 5_000_000), Verdict::Refused(&rows[1]));
    assert_eq!(
        judge(&rows, 9_000_000 + LEEWAY_MS + 1),
        Verdict::New {
            not_before_ms: Some(9_000_000)
        }
    );
}

#[test]
fn a_newest_row_whose_older_rows_were_confirmed_but_whose_own_call_was_not_stays_denied() {
    let rows = [confirmed(1, 1_000), unconfirmed(2)];
    assert_eq!(judge(&rows, 1_000_000_000), Verdict::Refused(&rows[1]));
}

#[test]
fn approving_after_an_earlier_revoke_bounds_the_grant_by_the_later_of_the_inherited_bound_and_the_time()
 {
    let pend = grant(2, GrantState::Pending);
    let id = pend.id.clone();
    // A first grant of a pair has no bound; a deny leaves none either, and an Allow again bound is inherited.
    assert_eq!(
        approval_bound(std::slice::from_ref(&pend), &id, 9_000),
        None
    );
    let inherited = bounded(1, GrantState::Revoked, 4_000);
    assert_eq!(
        approval_bound(&[inherited.clone(), pend.clone()], &id, 9_000),
        Some(9_000)
    );
    assert_eq!(
        approval_bound(&[inherited, pend.clone()], &id, 3_000),
        Some(4_000)
    );
    assert_eq!(
        approval_bound(&[confirmed(1, 7_000), pend.clone()], &id, 8_000),
        Some(8_000)
    );
    assert_eq!(
        approval_bound(&[confirmed(1, 7_000), pend], &id, 5_000),
        Some(7_000)
    );
}

#[test]
fn allow_again_bounds_the_new_grant_by_the_later_of_the_pairs_bound_and_the_time_of_the_act() {
    assert_eq!(allow_again_bound(&[], 500), 500);
    // The revoke of the unconfirmed row was at 1,000: the bound is not before it.
    assert_eq!(allow_again_bound(&[unconfirmed(1)], 500), 1_000);
    assert_eq!(allow_again_bound(&[unconfirmed(1)], 2_000), 2_000);
    assert_eq!(allow_again_bound(&[confirmed(1, 900)], 500), 900);
    assert_eq!(allow_again_bound(&[confirmed(1, 900)], 1_200), 1_200);
    assert_eq!(
        allow_again_bound(
            &[bounded(1, GrantState::Revoked, 2_000), confirmed(2, 900)],
            1_200
        ),
        2_000
    );
}

#[test]
fn the_backoff_is_five_seconds_thirty_seconds_five_minutes_thirty_minutes_then_two_hours() {
    assert_eq!(
        REVOKE_BACKOFF_MS,
        [5_000, 30_000, 300_000, 1_800_000, 7_200_000]
    );
    assert_eq!(REVOKE_GIVE_UP_MS, 86_400_000);
    let waits: Vec<u64> = (1..=8).map(|n| next_retry(0, n, 0).unwrap()).collect();
    assert_eq!(
        waits,
        [
            5_000, 30_000, 300_000, 1_800_000, 7_200_000, 7_200_000, 7_200_000, 7_200_000
        ]
    );
    // The wait counts from the time of the answer.
    assert_eq!(next_retry(0, 1, 1_000), Some(6_000));
    // Zero attempts is the first wait too, and an absurd count is the last step, not a panic.
    assert_eq!(next_retry(0, 0, 0), Some(5_000));
    assert_eq!(next_retry(0, u32::MAX, 0), Some(7_200_000));
}

#[test]
fn the_calls_stop_when_the_next_would_fall_after_a_day() {
    let revoked = 1_000_000;
    let day = revoked + REVOKE_GIVE_UP_MS;
    // The last wait that fits ends exactly at the day: allowed. One millisecond more is not.
    assert_eq!(next_retry(revoked, 5, day - 7_200_000), Some(day));
    assert_eq!(next_retry(revoked, 5, day - 7_200_000 + 1), None);
    assert_eq!(next_retry(revoked, 1, day), None);
    // A time far past the end, and a clock at the top of the range, give up and do not wrap.
    assert_eq!(next_retry(revoked, 1, u64::MAX), None);
    assert_eq!(next_retry(u64::MAX, 1, u64::MAX), Some(u64::MAX));
}

#[test]
fn the_last_use_is_written_at_the_first_use_and_then_once_a_minute() {
    assert_eq!(LAST_USED_EVERY_MS, 60_000);
    assert!(last_used_due(None, 0));
    assert!(!last_used_due(Some(1_000), 1_000));
    assert!(!last_used_due(Some(1_000), 1_000 + LAST_USED_EVERY_MS - 1));
    assert!(last_used_due(Some(1_000), 1_000 + LAST_USED_EVERY_MS));
    // A clock that went back is not due; one that went far ahead is.
    assert!(!last_used_due(Some(5_000_000), 1_000));
    assert!(last_used_due(Some(0), u64::MAX));
}

#[test]
fn a_slot_is_free_below_both_caps() {
    assert_eq!((MAX_GRANTS_PER_PERSON, MAX_GRANTS_PER_WORKSPACE), (20, 100));
    assert!(slot_free(0, 0));
    assert!(slot_free(19, 99));
    assert!(!slot_free(20, 0));
    assert!(!slot_free(0, 100));
    assert!(!slot_free(20, 100));
    assert!(!slot_free(usize::MAX, 0));
    assert!(slot_free(19, 0) && slot_free(0, 99));
}

#[test]
fn a_bound_is_never_before_the_last_revoke_even_when_the_clock_went_back() {
    let revoked_at = |n: u8, at: u64| Grant {
        revoked_ms: Some(at),
        idp_revoke: IdpRevoke::Queued,
        ..grant(n, GrantState::Revoked)
    };
    let pend = grant(3, GrantState::Pending);
    let id = pend.id.clone();
    // Approved at 5,000 although the pair was revoked at 9,000 by a clock that is now behind.
    let pair = [revoked_at(1, 9_000), pend.clone()];
    assert_eq!(approval_bound(&pair, &id, 5_000), Some(9_000));
    assert_eq!(allow_again_bound(&pair, 5_000), 9_000);
    // The later of the two revokes counts, and a later act still wins.
    let pair = [revoked_at(1, 9_000), revoked_at(2, 12_000), pend];
    assert_eq!(approval_bound(&pair, &id, 5_000), Some(12_000));
    assert_eq!(allow_again_bound(&pair, 20_000), 20_000);
    // A denied grant is a revoke too, and a pair with no revoke has no floor.
    let denied = Grant {
        revoked_ms: Some(7_000),
        ..grant(4, GrantState::Revoked)
    };
    assert_eq!(allow_again_bound(&[denied], 1_000), 7_000);
    assert_eq!(
        allow_again_bound(&[grant(5, GrantState::Pending)], 1_000),
        1_000
    );
}
