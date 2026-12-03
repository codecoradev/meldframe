//! The pending login (ADR-0022, slice 5b): state, nonce and verifier made from injected bytes, kept as one record, and
//! its check on the callback. The record is consumed by value, so one record is one callback.

// Under WASM these tests run through wasm-bindgen-test (`just wasm-test`), from the same source as the native run.
#[cfg(target_arch = "wasm32")]
use wasm_bindgen_test::wasm_bindgen_test as test;

mod common;

use common::login::*;
use meldframe_oidc::{ATTEMPT_LIFETIME_SECS, Attempt, AttemptError, CallbackError as E, Returned};

const ISSUER: &str = "https://gatehouse.example";

fn finish(state: &str, iss: Option<&str>, now: u64) -> Result<(), E> {
    attempt()
        .finish(Returned { state, iss }, ISSUER, now)
        .map(|_| ())
}

#[test]
fn state_nonce_and_verifier_come_from_the_injected_bytes() {
    let a = attempt();
    assert_eq!(
        (a.state(), a.nonce(), a.verifier().expose()),
        (STATE, NONCE, VERIFIER)
    );
    assert_eq!(a.challenge(), CHALLENGE);
    assert_eq!(a.created_at(), T0);
    // 256 bits each, written as 43 characters of base64url, and no two of the three alike.
    assert!(a.state().len() == 43 && a.nonce().len() == 43);
    assert!(a.state() != a.nonce() && a.nonce() != a.verifier().expose());
    // Other bytes, other values.
    let mut other = entropy();
    other[0] ^= 1;
    assert_ne!(Attempt::begin(&other, T0).unwrap().state(), STATE);
}

#[test]
fn bytes_that_cannot_be_random_make_no_attempt() {
    let refused = |e: [u8; 96]| Attempt::begin(&e, T0).map(|_| ()).unwrap_err();
    for fill in [0u8, 0xff, 0x41] {
        assert_eq!(refused([fill; 96]), AttemptError::WeakEntropy, "{fill:#x}");
        for chunk in 0..3 {
            let mut e = entropy();
            e[chunk * 32..chunk * 32 + 32].fill(fill);
            assert_eq!(
                refused(e),
                AttemptError::WeakEntropy,
                "{fill:#x} in {chunk}"
            );
        }
    }
    // Two of the three alike: a state that is the verifier would publish the verifier in the URL.
    for (from, to) in [(0, 32), (0, 64), (32, 64)] {
        let mut e = entropy();
        e.copy_within(from..from + 32, to);
        assert_eq!(refused(e), AttemptError::WeakEntropy, "{from} into {to}");
    }
    assert_eq!(AttemptError::WeakEntropy.code(), "entropy_weak");
}

#[test]
fn the_good_callback_hands_over_the_verifier_and_the_nonce() {
    let a = attempt();
    let got = a
        .finish(
            Returned {
                state: STATE,
                iss: None,
            },
            ISSUER,
            T0 + 30,
        )
        .unwrap();
    assert_eq!((got.verifier().expose(), got.nonce()), (VERIFIER, NONCE));
    assert_eq!(got.created_at(), T0);
}

#[test]
fn a_state_that_is_not_the_one_sent_is_refused() {
    let long = "A".repeat(513);
    let mut upper = STATE.to_owned();
    upper.replace_range(0..1, "B");
    let mut last = STATE.to_owned();
    last.replace_range(42..43, "Z");
    let cases = [
        "",
        " ",
        &upper,
        &last,
        &STATE[..42],
        &STATE[1..],
        &format!("{STATE}x"),
        &format!("{STATE}{STATE}"),
        &format!("{STATE}\0"),
        &format!(" {STATE}"),
        &format!("{STATE}%00"),
        &STATE.to_lowercase(),
        NONCE,
        VERIFIER,
        &long,
        "é",
    ];
    for state in cases {
        assert_eq!(finish(state, None, T0 + 1), Err(E::State), "{state:?}");
    }
}

#[test]
fn the_issuer_is_judged_only_when_the_response_names_one() {
    // RFC 9207: the parameter is optional, and when it is there it must be the configured issuer, to the byte.
    assert_eq!(finish(STATE, None, T0 + 1), Ok(()));
    assert_eq!(finish(STATE, Some(ISSUER), T0 + 1), Ok(()));
    for iss in [
        "",
        "https://evil.example",
        "https://gatehouse.example/",
        "https://GATEHOUSE.example",
        "http://gatehouse.example",
        " https://gatehouse.example",
        "https://gatehouse.example.evil.example",
    ] {
        assert_eq!(finish(STATE, Some(iss), T0 + 1), Err(E::Issuer), "{iss:?}");
    }
    // A configuration with no issuer matches no response that names one.
    let r = attempt().finish(
        Returned {
            state: STATE,
            iss: Some(""),
        },
        "",
        T0 + 1,
    );
    assert_eq!(r.map(|_| ()), Err(E::Issuer));
}

#[test]
fn an_attempt_lives_ten_minutes() {
    assert_eq!(ATTEMPT_LIFETIME_SECS, 600);
    for (now, want) in [
        (T0, Ok(())),
        (T0 + 599, Ok(())),
        (T0 + 600, Err(E::Expired)),
        (T0 + 601, Err(E::Expired)),
        (T0 + 86_400, Err(E::Expired)),
        (u64::MAX, Err(E::Expired)),
        // The clock may be a little behind the one that wrote the record, but not an hour.
        (T0 - 60, Ok(())),
        (T0 - 61, Err(E::Expired)),
        (0, Err(E::Expired)),
    ] {
        assert_eq!(finish(STATE, None, now), want, "now = {now}");
    }
    // A record made at the end of time does not wrap around.
    let late = Attempt::begin(&entropy(), u64::MAX).unwrap();
    assert_eq!(
        late.finish(
            Returned {
                state: STATE,
                iss: None
            },
            ISSUER,
            5
        )
        .map(|_| ()),
        Err(E::Expired)
    );
    let early = Attempt::begin(&entropy(), 0).unwrap();
    assert!(
        early
            .finish(
                Returned {
                    state: STATE,
                    iss: None
                },
                ISSUER,
                599
            )
            .is_ok()
    );
}

#[test]
fn the_checks_run_in_a_fixed_order_and_the_state_is_first() {
    // A wrong state of an old record says "state", so no one without the state learns how old a record is.
    assert_eq!(finish("x", Some("x"), T0 + 9999), Err(E::State));
    assert_eq!(finish(STATE, Some("x"), T0 + 9999), Err(E::Issuer));
    assert_eq!(finish(STATE, None, T0 + 9999), Err(E::Expired));
}

#[test]
fn the_codes_are_the_stable_ones_of_the_login_page() {
    for (e, code, login_error) in [
        (E::State, "state_mismatch", "state"),
        (E::Issuer, "issuer_mismatch", "issuer"),
        (E::Expired, "attempt_expired", "expired"),
    ] {
        assert_eq!((e.code(), e.to_string().as_str()), (code, code));
        assert_eq!(e.login_error(), login_error);
    }
}

#[test]
fn a_stored_record_is_read_back_only_in_the_shape_it_was_made() {
    let a = attempt();
    let back =
        Attempt::restore(a.state(), a.nonce(), a.verifier().expose(), a.created_at()).unwrap();
    assert!(
        back.finish(
            Returned {
                state: STATE,
                iss: None
            },
            ISSUER,
            T0
        )
        .is_ok()
    );
    let long = "a".repeat(44);
    for (state, nonce, verifier) in [
        (&STATE[..42], NONCE, VERIFIER),
        (STATE, &NONCE[..42], VERIFIER),
        (STATE, NONCE, &VERIFIER[..42]),
        (&long[..], NONCE, VERIFIER),
        (STATE, &long[..], VERIFIER),
        // 43 characters that decode to 32 bytes only by dropping bits that are not zero: not what `begin` writes.
        (
            "AAECAwQFBgcICQoLDA0ODxAREhMUFRYXGBkaGxwdHh9",
            NONCE,
            VERIFIER,
        ),
        (
            STATE,
            "ICEiIyQlJicoKSorLC0uLzAxMjM0NTY3ODk6Ozw9Pj9",
            VERIFIER,
        ),
        // A state that carries a parameter of its own.
        (
            "AAECAwQFBgcICQoLDA0ODxAREhMUFRYXGBkaGxw&x=1",
            NONCE,
            VERIFIER,
        ),
        (
            "AAECAwQFBgcICQoLDA0ODxAREhMUFRYXGBkaGxwdHh=",
            NONCE,
            VERIFIER,
        ),
        (
            STATE,
            "ICEiIyQlJicoKSorLC0uLzAxMjM0NTY3ODk6Ozw9Pj+",
            VERIFIER,
        ),
        // The verifier is the RFC's: `+` and `/` are not in its alphabet, so a standard-alphabet text is refused.
        (STATE, NONCE, "QEFCQ0RFRkdISUpLTE1OT1BRUlNUVVZXWFlaW1xdXl+"),
        // The same text for two of the three.
        (STATE, STATE, VERIFIER),
        (STATE, NONCE, STATE),
        (STATE, NONCE, NONCE),
        ("", "", ""),
    ] {
        let r = Attempt::restore(state, nonce, verifier, T0);
        assert_eq!(
            r.map(|_| ()),
            Err(AttemptError::BadRecord),
            "{state} {nonce} {verifier}"
        );
    }
    assert_eq!(AttemptError::BadRecord.code(), "attempt_record_invalid");
}

#[test]
fn nothing_secret_reaches_a_log_line() {
    let a = attempt();
    let text = format!("{a:?}");
    for secret in [STATE, NONCE, VERIFIER] {
        assert!(
            !text.contains(secret) && !text.contains(&secret[..10]),
            "{text}"
        );
    }
    let got = a
        .finish(
            Returned {
                state: STATE,
                iss: None,
            },
            ISSUER,
            T0,
        )
        .unwrap();
    let text = format!("{got:?}");
    for secret in [NONCE, VERIFIER] {
        assert!(
            !text.contains(secret) && !text.contains(&secret[..10]),
            "{text}"
        );
    }
}
