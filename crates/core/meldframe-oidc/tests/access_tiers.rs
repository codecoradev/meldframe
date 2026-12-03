//! What the tiers a token names come to (ADR-0022, slice 6): with the tier words off the grant's cap alone decides, when
//! they are required the token must name `meldframe:read` and its tiers are narrowed to the cap, and a scope that is
//! not text or not good is refused in both modes. Every case is signed with a good key and changes one thing.

// Under WASM these tests run through wasm-bindgen-test (`just wasm-test`), from the same source as the native run.
#[cfg(target_arch = "wasm32")]
use wasm_bindgen_test::wasm_bindgen_test as test;

mod common;

use common::access::*;
use meldframe_oidc::{AccessError as E, ScopeError as S, TierMode, TierSet};
use serde_json::json;

fn tiers(read: bool, change: bool, delete: bool) -> TierSet {
    TierSet::new(read, change, delete)
}

#[test]
fn with_tier_words_off_the_cap_alone_decides() {
    let cap = tiers(true, true, false);
    for scope in [
        "openid",
        "openid meldframe:delete",
        "meldframe:read",
        "meldframe:read meldframe:change meldframe:delete",
        "meldframe:change",
    ] {
        let t = check_with(TierMode::Off, &scope_of(scope)).unwrap();
        assert_eq!(t.effective_tiers(cap), cap, "{scope}");
        // A token cannot raise the cap by naming a tier, and a token that names fewer does not lower it.
        assert_eq!(t.effective_tiers(TierSet::all()), TierSet::all(), "{scope}");
        assert_eq!(t.effective_tiers(TierSet::none()), TierSet::none());
    }
    // With the tiers off the claim is not read: the words are not kept and no tier is claimed.
    let t = check_with(TierMode::Off, &scope_of("openid meldframe:delete")).unwrap();
    assert_eq!(t.claimed_tiers(), TierSet::none());
    assert!(t.scopes().is_empty());
}

#[test]
fn when_required_a_token_without_the_read_tier_is_refused() {
    for scope in [
        "openid",
        "openid offline_access",
        "meldframe:change",
        "meldframe:delete",
        "meldframe:change meldframe:delete",
        "Meldframe:Read",
        "meldframe:READ",
        "meldframe:read:",
        "meldframe:reads",
        "meldframe:read,meldframe:change",
    ] {
        let r = check_with(TierMode::Required, &scope_of(scope));
        assert_eq!(r.map(|_| ()), Err(E::TierMissing), "{scope}");
    }
    for scope in [
        "meldframe:read",
        "openid meldframe:read",
        "meldframe:read openid",
        "meldframe:read meldframe:delete",
    ] {
        assert!(
            check_with(TierMode::Required, &scope_of(scope)).is_ok(),
            "{scope}"
        );
    }
}

#[test]
fn when_required_the_tiers_are_the_tokens_within_the_cap() {
    let token = |scope: &str| check_with(TierMode::Required, &scope_of(scope)).unwrap();
    let t = token("meldframe:read meldframe:delete");
    assert_eq!(t.claimed_tiers(), tiers(true, false, true));
    // The cap is the ceiling: a tier the token names that the cap lacks is dropped.
    assert_eq!(
        t.effective_tiers(tiers(true, true, false)),
        tiers(true, false, false)
    );
    assert_eq!(
        t.effective_tiers(tiers(true, false, false)),
        tiers(true, false, false)
    );
    assert_eq!(t.effective_tiers(TierSet::all()), tiers(true, false, true));
    // A tier the cap holds that the token does not name is not given.
    let read_only = token("meldframe:read");
    assert_eq!(
        read_only.effective_tiers(TierSet::all()),
        tiers(true, false, false)
    );
    // The tier a cap allows is not the tier the token reached for.
    assert_eq!(
        read_only.effective_tiers(tiers(false, true, true)),
        TierSet::none()
    );
    assert_eq!(t.effective_tiers(TierSet::none()), TierSet::none());
    // A token never ends up with more than the cap.
    let all = token("meldframe:read meldframe:change meldframe:delete");
    for bits in 0..8u8 {
        let cap = tiers(bits & 1 != 0, bits & 2 != 0, bits & 4 != 0);
        assert_eq!(all.effective_tiers(cap), cap);
    }
}

#[test]
fn when_required_a_scope_that_is_not_text_or_not_a_good_text_is_refused() {
    let m = TierMode::Required;
    assert_eq!(
        check_with(m, &without("scope")).map(|_| ()),
        Err(E::Scope(S::Missing))
    );
    for not_text in [
        json!(null),
        json!(7),
        json!(true),
        json!(["openid", "meldframe:read"]),
        json!({"meldframe:read": true}),
    ] {
        let r = check_with(m, &with_claim("scope", not_text.clone()));
        assert_eq!(r.map(|_| ()), Err(E::Scope(S::NotText)), "{not_text}");
    }
    for (text, e) in [
        ("", S::Empty),
        (" ", S::Malformed),
        ("meldframe:read  profile", S::Malformed),
        ("meldframe:read pro\"file", S::Malformed),
        ("meldframe:read pro\\file", S::Malformed),
        ("meldframe:read caf\u{e9}", S::Malformed),
    ] {
        let r = check_with(m, &scope_of(text));
        assert_eq!(r.map(|_| ()), Err(E::Scope(e)), "{text:?}");
    }
    let long = scope_of(&format!("meldframe:read {}", "s".repeat(513)));
    assert_eq!(check_with(m, &long).map(|_| ()), Err(E::Scope(S::TooLong)));
    let many = (0..17)
        .map(|i| format!("w{i}"))
        .collect::<Vec<_>>()
        .join(" ");
    let r = check_with(m, &scope_of(&format!("meldframe:read {many}")));
    assert_eq!(r.map(|_| ()), Err(E::Scope(S::TooMany)));
}

#[test]
fn when_required_a_repeated_word_is_read_once() {
    let t = check_with(
        TierMode::Required,
        &scope_of("meldframe:read openid meldframe:read meldframe:delete openid"),
    )
    .unwrap();
    assert_eq!(t.scopes(), ["meldframe:read", "openid", "meldframe:delete"]);
    assert_eq!(t.claimed_tiers(), tiers(true, false, true));
    // Repeating a tier word reaches no further than naming it once.
    assert_eq!(t.effective_tiers(TierSet::all()), tiers(true, false, true));
}

#[test]
fn with_tier_words_off_the_scope_is_never_read_and_never_refuses() {
    for scope in [
        json!(null),
        json!(7),
        json!(["openid"]),
        json!(""),
        json!(" "),
        json!("openid  profile"),
        json!("pro\"file"),
        json!("caf\u{e9}"),
        json!("a a"),
        json!("s".repeat(1_500)),
    ] {
        let t = check_with(TierMode::Off, &with_claim("scope", scope.clone())).unwrap();
        assert!(t.scopes().is_empty(), "{scope}");
        assert_eq!(t.claimed_tiers(), TierSet::none(), "{scope}");
        assert_eq!(
            t.effective_tiers(tiers(true, true, false)),
            tiers(true, true, false)
        );
    }
    // A token with no scope at all is as good.
    assert!(check_with(TierMode::Off, &without("scope")).is_ok());
}

#[test]
fn a_scope_refusal_never_repeats_the_scope() {
    let r = check_with(
        TierMode::Required,
        &scope_of("meldframe:read SECRET-WORD\u{7f}"),
    )
    .map(|_| ())
    .unwrap_err();
    assert!(!format!("{r} {r:?}").contains("SECRET"));
}
