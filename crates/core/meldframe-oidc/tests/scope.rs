//! The `scope` text and the risk tiers it names on the wire (ADR-0022, slice 6): the text is split by the grammar of
//! RFC 6749 and bounded, unknown words are ignored, the three tier words are exact and independent, and a set of
//! tiers is only ever narrowed by an intersection.

// Under WASM these tests run through wasm-bindgen-test (`just wasm-test`), from the same source as the native run.
#[cfg(target_arch = "wasm32")]
use wasm_bindgen_test::wasm_bindgen_test as test;

use meldframe_oidc::{
    MAX_SCOPE_BYTES, MAX_SCOPES, SCOPE_CHANGE, SCOPE_DELETE, SCOPE_READ, ScopeError as S, TierSet,
    scope_words,
};

fn words(text: &str) -> Result<Vec<String>, S> {
    scope_words(text)
}

fn tiers(read: bool, change: bool, delete: bool) -> TierSet {
    TierSet::new(read, change, delete)
}

#[test]
fn the_wire_strings_and_the_bounds_are_the_ones_of_the_decision() {
    assert_eq!(SCOPE_READ, "meldframe:read");
    assert_eq!(SCOPE_CHANGE, "meldframe:change");
    assert_eq!(SCOPE_DELETE, "meldframe:delete");
    assert_eq!((MAX_SCOPE_BYTES, MAX_SCOPES), (512, 16));
}

#[test]
fn a_scope_is_words_separated_by_one_space() {
    assert_eq!(words("openid").unwrap(), ["openid"]);
    assert_eq!(
        words("openid profile email offline_access").unwrap(),
        ["openid", "profile", "email", "offline_access"]
    );
    // Every visible ASCII character but the quote and the backslash may be in a word (RFC 6749 section 3.3).
    assert_eq!(words("a:b/c.d-e_f~g%20,h+i=j#k").unwrap().len(), 1);
    assert_eq!(words("meldframe:read,meldframe:delete").unwrap().len(), 1);
    // Case is kept: `Openid` and `openid` are two words.
    assert_eq!(words("openid Openid").unwrap(), ["openid", "Openid"]);
}

#[test]
fn text_that_is_not_the_grammar_is_refused() {
    for bad in [
        " openid",
        "openid ",
        "openid  profile",
        " ",
        "  ",
        "openid\tprofile",
        "openid\nprofile",
        "openid\rprofile",
        "openid\u{000b}profile",
        "openid\u{000c}profile",
        "openid\u{a0}profile",
        "openid\u{2003}profile",
        "openid\u{2028}profile",
        "openid\u{200b}",
        "open\"id",
        "open\\id",
        "open\u{0}id",
        "open\u{1b}id",
        "open\u{7f}id",
        "caf\u{e9}",
        "\u{202e}openid",
        "openid\u{feff}",
        "\u{1f600}",
    ] {
        assert_eq!(words(bad), Err(S::Malformed), "{bad:?}");
    }
}

#[test]
fn the_text_is_not_empty_and_not_longer_than_512_bytes() {
    assert_eq!(words(""), Err(S::Empty));
    let one = "s".repeat(MAX_SCOPE_BYTES);
    assert_eq!(words(&one).unwrap().len(), 1);
    assert_eq!(words(&format!("{one}s")), Err(S::TooLong));
    // Bytes, not characters: 257 two-byte characters are 514 bytes, and are not the grammar either, but the size
    // is read first.
    assert_eq!(words(&"\u{e9}".repeat(257)), Err(S::TooLong));
    assert_eq!(words(&"s ".repeat(10_000)), Err(S::TooLong));
}

#[test]
fn at_most_16_words_and_a_repeat_is_read_once() {
    let n = |count: usize| {
        (0..count)
            .map(|i| format!("w{i}"))
            .collect::<Vec<_>>()
            .join(" ")
    };
    assert_eq!(words(&n(16)).unwrap().len(), 16);
    assert_eq!(words(&n(17)), Err(S::TooMany));
    assert_eq!(words(&n(100)), Err(S::TooMany));
    // The count is of the words as written: 17 words that repeat are still 17, and refused.
    assert_eq!(words(&format!("{} w0", n(16))), Err(S::TooMany));
    assert_eq!(words(&format!("{} w0", n(17))), Err(S::TooMany));
    // A repeat is tolerated and dropped, at the first place of the word.
    for (text, read) in [
        ("a a", vec!["a"]),
        ("openid profile openid", vec!["openid", "profile"]),
        ("meldframe:read meldframe:read", vec![SCOPE_READ]),
        (
            "x meldframe:read x meldframe:read y",
            vec!["x", SCOPE_READ, "y"],
        ),
    ] {
        assert_eq!(words(text).unwrap(), read, "{text}");
    }
    // A repeat does not hide a fault: the grammar is judged on every word as written.
    assert_eq!(words("a a\\"), Err(S::Malformed));
    assert_eq!(words("a  a"), Err(S::Malformed));
    // Words that differ by a letter's case are two words.
    assert_eq!(words("a A").unwrap(), ["a", "A"]);
    // A repeated tier word names the tier once.
    assert_eq!(
        TierSet::from_words(&words("meldframe:delete meldframe:delete").unwrap()),
        tiers(false, false, true)
    );
}

#[test]
fn the_tier_words_are_exact() {
    let of = |ws: &[&str]| TierSet::from_words(ws);
    assert_eq!(of(&[SCOPE_READ]), tiers(true, false, false));
    assert_eq!(of(&[SCOPE_CHANGE]), tiers(false, true, false));
    assert_eq!(of(&[SCOPE_DELETE]), tiers(false, false, true));
    assert_eq!(
        of(&["openid", SCOPE_DELETE, "offline_access", SCOPE_READ]),
        tiers(true, false, true)
    );
    assert_eq!(
        of(&[SCOPE_READ, SCOPE_CHANGE, SCOPE_DELETE]),
        TierSet::all()
    );
    assert_eq!(of(&[]), TierSet::none());
    // Nothing that only looks like one is a tier.
    for look_alike in [
        "Meldframe:Read",
        "MELDFRAME:READ",
        "meldframe:READ",
        "meldframe:reads",
        "meldframe:read:",
        "meldframe:read:delete",
        "meldframe:*",
        "meldframe:admin",
        "meldframe:all",
        "meldframe:",
        "meldframe",
        "read",
        "delete",
        "meldframe/read",
        "meldframe.read",
        "meldframe:read,meldframe:delete",
        "https://meldframe.example/meldframe:read",
        "meldframe:read\u{200b}",
        "\u{ff4d}eldframe:read",
        "",
    ] {
        assert_eq!(of(&[look_alike]), TierSet::none(), "{look_alike:?}");
    }
}

#[test]
fn the_tiers_are_independent_and_never_imply_each_other() {
    // Read is not implied by change or delete, and delete does not bring change.
    for t in [
        tiers(false, true, false),
        tiers(false, false, true),
        tiers(false, true, true),
    ] {
        assert!(!t.read());
    }
    assert!(!tiers(true, false, true).change());
    assert!(!tiers(true, true, false).delete());
    assert_eq!(TierSet::default(), TierSet::none());
    assert!(TierSet::none().is_empty() && !TierSet::all().is_empty());
    assert!(!tiers(false, false, true).is_empty());
}

#[test]
fn the_words_of_a_set_are_in_the_fixed_order() {
    assert_eq!(TierSet::none().words(), Vec::<&str>::new());
    assert_eq!(
        TierSet::all().words(),
        [SCOPE_READ, SCOPE_CHANGE, SCOPE_DELETE]
    );
    assert_eq!(tiers(true, false, true).words(), [SCOPE_READ, SCOPE_DELETE]);
    assert_eq!(tiers(false, true, false).words(), [SCOPE_CHANGE]);
}

#[test]
fn an_intersection_keeps_only_what_both_hold() {
    let all: Vec<TierSet> = (0..8u8)
        .map(|b| tiers(b & 1 != 0, b & 2 != 0, b & 4 != 0))
        .collect();
    for a in &all {
        for b in &all {
            let i = a.intersect(*b);
            assert_eq!(i, b.intersect(*a));
            assert_eq!(i.read(), a.read() && b.read());
            assert_eq!(i.change(), a.change() && b.change());
            assert_eq!(i.delete(), a.delete() && b.delete());
        }
        assert_eq!(a.intersect(TierSet::none()), TierSet::none());
        assert_eq!(a.intersect(TierSet::all()), *a);
    }
}
