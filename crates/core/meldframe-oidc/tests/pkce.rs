//! PKCE (RFC 7636, ADR-0022 slice 5b): the verifier's rules, the S256 challenge, and a verifier made from injected bytes.

// Under WASM these tests run through wasm-bindgen-test (`just wasm-test`), from the same source as the native run.
#[cfg(target_arch = "wasm32")]
use wasm_bindgen_test::wasm_bindgen_test as test;

mod common;

use common::login::*;
use meldframe_oidc::{PkceError as E, Verifier};

#[test]
fn the_rfc_7636_appendix_b_vector() {
    let v = Verifier::parse("dBjftJeZ4CVP-mB92K27uhbUJU1p1r_wW1gFWFOEjXk").unwrap();
    assert_eq!(v.challenge(), "E9Melhoa2OwvFrEMTJguCHaoeK1t8URWbuGJSstw-cM");
}

#[test]
fn a_verifier_made_from_32_bytes_is_43_characters_and_its_challenge_is_s256() {
    let v = Verifier::from_bytes(&std::array::from_fn(|i| 64 + i as u8));
    assert_eq!(v.expose(), VERIFIER);
    assert_eq!(v.expose().len(), 43);
    assert_eq!(v.challenge(), CHALLENGE);
    // Not "plain": the challenge is a hash, not the verifier itself, and has no padding.
    assert_ne!(v.challenge(), v.expose());
    assert!(!v.challenge().contains('='));
    assert_eq!(meldframe_oidc::PKCE_METHOD, "S256");
}

#[test]
fn the_length_of_a_verifier_is_43_to_128() {
    for (len, ok) in [
        (0, Err(E::TooShort)),
        (1, Err(E::TooShort)),
        (42, Err(E::TooShort)),
    ] {
        assert_eq!(Verifier::parse(&"a".repeat(len)).map(|_| ()), ok, "{len}");
    }
    for len in [43, 44, 64, 127, 128] {
        assert!(Verifier::parse(&"a".repeat(len)).is_ok(), "{len}");
    }
    for len in [129, 130, 4096, 100_000] {
        assert_eq!(
            Verifier::parse(&"a".repeat(len)).map(|_| ()),
            Err(E::TooLong),
            "{len}"
        );
    }
}

#[test]
fn a_verifier_holds_the_unreserved_characters_and_nothing_else() {
    // All 66 unreserved characters are taken, in one verifier.
    let all = "ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789-._~";
    assert_eq!(all.len(), 66);
    assert!(Verifier::parse(all).is_ok());
    let base = "a".repeat(43);
    for bad in [
        " ",
        "+",
        "/",
        "=",
        "%",
        "&",
        "?",
        "#",
        "\"",
        "'",
        "\\",
        ",",
        ";",
        ":",
        "@",
        "\n",
        "\r",
        "\t",
        "\0",
        "\u{7f}",
        "é",
        "\u{202e}",
        "\u{200b}",
        "\u{1f300}",
    ] {
        for at in [0, 20, 42] {
            let mut s = base.clone();
            s.replace_range(at..at + 1, bad);
            assert_eq!(
                Verifier::parse(&s).map(|_| ()),
                Err(E::BadCharacter),
                "{bad:?}"
            );
        }
    }
    // A bad character is refused before the length is judged only when the text is long enough to be judged at all.
    assert_eq!(Verifier::parse("é").map(|_| ()), Err(E::TooShort));
}

#[test]
fn a_verifier_is_never_written_to_a_log_line() {
    let v = Verifier::parse(VERIFIER).unwrap();
    let text = format!("{v:?}");
    assert!(
        !text.contains(VERIFIER) && !text.contains(&VERIFIER[..8]),
        "{text}"
    );
    for (e, code) in [
        (E::TooShort, "pkce_verifier_too_short"),
        (E::TooLong, "pkce_verifier_too_long"),
        (E::BadCharacter, "pkce_verifier_bad_character"),
    ] {
        assert_eq!(e.code(), code);
        assert_eq!(e.to_string(), code);
    }
}
