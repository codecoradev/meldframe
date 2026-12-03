//! The replay set of back-channel logout tokens (ADR-0022, slice 6): a pure, bounded structure with an injected clock.
//! A `jti` is kept until its token's `exp` plus the leeway, a live one is never evicted to make room (a full set
//! refuses, so a replay is never let through by a flood), and a refusal changes nothing.

// Under WASM these tests run through wasm-bindgen-test (`just wasm-test`), from the same source as the native run.
#[cfg(target_arch = "wasm32")]
use wasm_bindgen_test::wasm_bindgen_test as test;

mod common;

use common::logout::*;
use meldframe_oidc::{
    LEEWAY_SECS, MAX_REPLAY_ENTRIES, MAX_REPLAY_KEEP_SECS, ReplayError as E, ReplaySet,
};
use serde_json::json;

#[test]
fn the_bounds_are_the_ones_of_the_decision() {
    // A logout token is at most 120 seconds long and may be 60 ahead of the clock, and is judged until 60 past its `exp`.
    assert_eq!(MAX_REPLAY_KEEP_SECS, LEEWAY_SECS + 120 + LEEWAY_SECS);
    assert_eq!(MAX_REPLAY_ENTRIES, 4096);
    let set = ReplaySet::new();
    assert_eq!((set.len(), set.capacity(), set.is_empty()), (0, 4096, true));
}

#[test]
fn the_capacity_is_from_one_to_the_most() {
    for ok in [1, 2, 4095, 4096] {
        assert_eq!(ReplaySet::with_capacity(ok).unwrap().capacity(), ok);
    }
    for bad in [0, 4097, 10_000, usize::MAX] {
        assert_eq!(
            ReplaySet::with_capacity(bad).unwrap_err(),
            E::BadCapacity,
            "{bad}"
        );
    }
}

/// A fresh verified token for `payload`: the token is consumed by `accept`, so each call makes one.
fn token(payload: &serde_json::Value) -> meldframe_oidc::LogoutToken {
    read(payload).unwrap()
}

#[test]
fn a_verified_logout_token_is_accepted_once_and_hands_back_its_logout() {
    let mut set = ReplaySet::new();
    let a = set.accept(token(&logout_claims()), LOGOUT_NOW).unwrap();
    assert_eq!(
        (a.subject(), a.sid(), a.jti(), a.expires_at()),
        (
            Some("gh_subject"),
            Some("sid-1"),
            "j-logout-1",
            LOGOUT_NOW + 90
        )
    );
    assert_eq!(set.len(), 1);
    // The same token again, and another signed anew with the same claims, are the same replay: nothing is handed back.
    for now in [LOGOUT_NOW + 1, LOGOUT_NOW + 2] {
        let refused = set.accept(token(&logout_claims()), now).unwrap_err();
        assert_eq!(refused.error(), E::Replayed);
        assert!(refused.into_unrecorded().is_none());
    }
    // Another jti is another logout.
    let other = common::logout::with_claim("jti", json!("j-logout-2"));
    assert!(set.accept(token(&other), LOGOUT_NOW + 2).is_ok());
    // Until `exp` plus the leeway: the token's `exp` is LOGOUT_NOW + 90.
    let err = |set: &mut ReplaySet, now| set.accept(token(&logout_claims()), now).unwrap_err();
    assert_eq!(err(&mut set, LOGOUT_NOW + 90 + 59).error(), E::Replayed);
    assert_eq!(err(&mut set, LOGOUT_NOW + 90 + 60).error(), E::Expired);
}

#[test]
fn a_token_past_its_time_or_too_far_ahead_is_refused_with_no_logout() {
    let mut set = ReplaySet::new();
    // Judged at a time long after its `exp`: nothing to remember and nothing to act on.
    let late = set
        .accept(token(&logout_claims()), LOGOUT_NOW + 1_000)
        .unwrap_err();
    assert_eq!(late.error(), E::Expired);
    assert!(late.into_unrecorded().is_none());
    // Judged at a time long before: a verified token cannot be so far ahead of the clock.
    let early = set
        .accept(token(&logout_claims()), LOGOUT_NOW - 1_000)
        .unwrap_err();
    assert_eq!(early.error(), E::TooFar);
    assert!(early.into_unrecorded().is_none());
    assert!(set.is_empty());
}

#[test]
fn a_full_set_refuses_a_fresh_token_but_still_holds_its_logout_for_a_caller_that_fails_toward_sign_out()
 {
    let mut set = ReplaySet::with_capacity(1).unwrap();
    assert!(set.accept(token(&logout_claims()), LOGOUT_NOW).is_ok());
    let fresh = common::logout::with_claim("jti", json!("j-logout-2"));
    let refused = set.accept(token(&fresh), LOGOUT_NOW).unwrap_err();
    assert_eq!(refused.error(), E::Full);
    let logout = refused
        .into_unrecorded()
        .expect("a full set holds the logout");
    assert_eq!(
        (logout.subject(), logout.sid()),
        (Some("gh_subject"), Some("sid-1"))
    );
    // Nothing was evicted and nothing was added: the first token is still a replay, the second is not remembered.
    assert_eq!(set.len(), 1);
    let again = set.accept(token(&logout_claims()), LOGOUT_NOW).unwrap_err();
    assert_eq!(again.error(), E::Replayed);
    assert!(again.into_unrecorded().is_none());
    // The full set refuses the second token again: it was not recorded.
    let twice = set.accept(token(&fresh), LOGOUT_NOW).unwrap_err();
    assert_eq!(twice.error(), E::Full);
}

#[test]
fn a_logout_that_could_not_be_carried_out_is_forgotten_so_the_retry_is_taken_again() {
    // Ending the sessions failed after `accept`: without `forget` the provider's retry is a replay (done, nothing
    // ended) and the person stays signed in. With it the retry is a first delivery again.
    let mut set = ReplaySet::new();
    let first = set.accept(token(&logout_claims()), LOGOUT_NOW).unwrap();
    let replay = set
        .accept(token(&logout_claims()), LOGOUT_NOW + 1)
        .unwrap_err();
    assert_eq!(replay.error(), E::Replayed);
    assert!(set.forget(&first));
    assert!(set.is_empty());
    let retry = set.accept(token(&logout_claims()), LOGOUT_NOW + 2).unwrap();
    assert_eq!(
        (retry.subject(), retry.sid()),
        (Some("gh_subject"), Some("sid-1"))
    );
    // And that one is remembered as before: a third delivery is a replay.
    let third = set
        .accept(token(&logout_claims()), LOGOUT_NOW + 3)
        .unwrap_err();
    assert_eq!(third.error(), E::Replayed);
}

#[test]
fn forgetting_what_is_not_there_changes_nothing() {
    let mut set = ReplaySet::new();
    let other = common::logout::with_claim("jti", json!("j-logout-2"));
    let a = set.accept(token(&logout_claims()), LOGOUT_NOW).unwrap();
    let b = set.accept(token(&other), LOGOUT_NOW).unwrap();
    // Forgotten once, then the second call is a no-op, and the other entry is still kept.
    assert!(set.forget(&a));
    assert!(!set.forget(&a));
    assert_eq!(set.len(), 1);
    let still = set.accept(token(&other), LOGOUT_NOW + 1).unwrap_err();
    assert_eq!(still.error(), E::Replayed);
    // A stale logout does not take away the entry that another `accept` made for the same `jti`.
    let again = set.accept(token(&logout_claims()), LOGOUT_NOW + 2).unwrap();
    assert!(!set.forget(&a));
    assert_eq!(set.len(), 2);
    let replay = set
        .accept(token(&logout_claims()), LOGOUT_NOW + 3)
        .unwrap_err();
    assert_eq!(replay.error(), E::Replayed);
    assert!(set.forget(&again) && set.forget(&b));
    assert!(set.is_empty());
}

#[test]
fn the_logout_a_full_set_hands_back_was_never_recorded_so_there_is_nothing_to_forget() {
    let mut set = ReplaySet::with_capacity(1).unwrap();
    let kept = set.accept(token(&logout_claims()), LOGOUT_NOW).unwrap();
    let fresh = common::logout::with_claim("jti", json!("j-logout-2"));
    let unrecorded = set
        .accept(token(&fresh), LOGOUT_NOW)
        .unwrap_err()
        .into_unrecorded()
        .unwrap();
    assert!(!set.forget(&unrecorded));
    assert_eq!(set.len(), 1);
    assert!(set.forget(&kept));
}

#[test]
fn an_entry_that_has_expired_or_been_lengthened_is_forgotten_by_the_accept_that_made_it() {
    let mut set = ReplaySet::new();
    let first = set.accept(token(&logout_claims()), LOGOUT_NOW).unwrap();
    // A replay on a longer-lived token lengthens the entry; forgetting still removes it.
    let longer = common::logout::with_claim("exp", json!(LOGOUT_NOW + 100));
    assert_eq!(
        set.accept(token(&longer), LOGOUT_NOW + 1)
            .unwrap_err()
            .error(),
        E::Replayed
    );
    assert!(set.forget(&first));
    assert!(set.accept(token(&logout_claims()), LOGOUT_NOW + 2).is_ok());
    // Once the time has passed the entry is gone with it, and forgetting finds nothing.
    let gone = set
        .accept(
            token(&common::logout::with_claim("jti", json!("j-logout-3"))),
            LOGOUT_NOW + 3,
        )
        .unwrap();
    let later = LOGOUT_NOW + 90 + 60 + 1;
    let fresh = common::logout::changed(|c| {
        c.insert("jti".into(), json!("j-logout-4"));
        c.insert("iat".into(), json!(later - 10));
        c.insert("exp".into(), json!(later + 90));
    });
    // Verified and accepted at the same reading of the clock.
    assert!(set.accept(check_at(&fresh, later).unwrap(), later).is_ok());
    assert_eq!(set.len(), 1);
    assert!(!set.forget(&gone));
    assert_eq!(set.len(), 1);
}

#[test]
fn the_debug_and_display_text_of_a_logout_and_a_refusal_hold_no_value() {
    let mut set = ReplaySet::with_capacity(1).unwrap();
    let secret = |jti: &str| {
        let mut p = common::logout::with_claim("sub", json!("SECRET-SUB"));
        p["sid"] = json!("SECRET-SID");
        p["jti"] = json!(jti);
        p
    };
    let a = set
        .accept(token(&secret("SECRET-JTI")), LOGOUT_NOW)
        .unwrap();
    let refused = set
        .accept(token(&secret("SECRET-OTHER")), LOGOUT_NOW)
        .unwrap_err();
    let shown = format!("{a:?} {refused:?} {refused}");
    assert!(!shown.contains("SECRET"), "{shown}");
    let held = refused.into_unrecorded().unwrap();
    assert!(!format!("{held:?}").contains("SECRET"));
}

#[test]
fn every_refusal_has_a_distinct_stable_code_that_is_its_text() {
    let all = [
        E::BadJti,
        E::Expired,
        E::TooFar,
        E::Replayed,
        E::Full,
        E::BadCapacity,
    ];
    let codes: Vec<&str> = all.iter().map(|e| e.code()).collect();
    for (e, code) in all.iter().zip(&codes) {
        assert_eq!(e.to_string(), *code);
        assert!(
            code.bytes().all(|b| b.is_ascii_lowercase() || b == b'_'),
            "{code}"
        );
    }
    let mut sorted = codes.clone();
    sorted.sort();
    sorted.dedup();
    assert_eq!(sorted.len(), all.len());
}
