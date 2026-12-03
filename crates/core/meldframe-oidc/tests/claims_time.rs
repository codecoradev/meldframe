//! The hostile corpus, second half (ADR-0022, slice 5a-2): the time claims of a token whose signature is good. The clock
//! is the caller's (`Expect::now`), so every edge of the leeway is tried to the second.

// Under WASM these tests run through wasm-bindgen-test (`just wasm-test`), from the same source as the native run.
#[cfg(target_arch = "wasm32")]
use wasm_bindgen_test::wasm_bindgen_test as test;

mod common;

use common::*;
use meldframe_oidc::{Accept, Expect, LEEWAY_SECS, VerifyError as E, verify};
use serde_json::{Value, json};

#[test]
fn a_time_claim_is_a_whole_number_of_seconds() {
    let errors = [("exp", E::BadExp), ("iat", E::BadIat), ("nbf", E::BadNbf)];
    for (name, error) in errors {
        for bad in [
            json!("1800000000"),
            json!(1.5),
            json!(1.8e9),
            json!(-1),
            json!(null),
            json!(true),
            json!([1]),
            json!({"s": 1}),
            json!(1e308),
            json!(u64::MAX),
            json!(i64::MIN),
        ] {
            assert_eq!(outcome(&set(name, bad.clone())), Err(error), "{name} {bad}");
        }
    }
    // A number written with a fraction or an exponent is refused even when it is a whole number, and one that is not
    // JSON at all is a payload that is not read.
    for (name, error) in errors {
        for written in [
            "1800000000.0",
            "1800000000.5",
            "1.8e9",
            "18E8",
            "1800000000e0",
            "-0",
            "-0.0",
        ] {
            let text = time_text(name, written);
            assert_eq!(raw_outcome(text.as_bytes()), Err(error), "{name} {written}");
        }
        for written in [
            "+1800000000",
            "01800000000",
            ".5",
            "1.",
            "0x10",
            "NaN",
            "Infinity",
        ] {
            let text = time_text(name, written);
            assert_eq!(
                raw_outcome(text.as_bytes()),
                Err(E::Malformed),
                "{name} {written}"
            );
        }
    }
    assert_eq!(outcome(&drop_claim("exp")), Err(E::BadExp));
    assert_eq!(outcome(&drop_claim("iat")), Err(E::BadIat));
    assert_eq!(
        outcome(&drop_claim("nbf")),
        Ok(()),
        "nbf is the one time claim that may be absent"
    );
}

#[test]
fn a_number_beyond_what_a_time_can_be_is_refused() {
    // 2^53 is where an f64 stops holding every whole number; a verifier that read the time as a float would take the
    // second as the first. The integer is read as an integer and is far beyond year 9999 either way.
    let errors = [("exp", E::BadExp), ("iat", E::BadIat), ("nbf", E::BadNbf)];
    for (name, error) in errors {
        for beyond in [
            "253402300800",
            "9007199254740991",
            "9007199254740992",
            "9007199254740993",
            "18446744073709551615",
            "18446744073709551616",
            "99999999999999999999999999999999999999999999",
            "1e308",
        ] {
            let text = time_text(name, beyond);
            assert_eq!(raw_outcome(text.as_bytes()), Err(error), "{name} {beyond}");
        }
        // A number no f64 holds is not JSON the reader takes: the whole payload is refused.
        let text = time_text(name, "1e400");
        assert_eq!(
            raw_outcome(text.as_bytes()),
            Err(E::Malformed),
            "{name} 1e400"
        );
    }
}

#[test]
fn no_time_is_later_than_the_end_of_year_9999() {
    let day = DAY;
    // The last second of 9999 is a time, read to the second, and at that clock the token is good for its life.
    let last = times(END_OF_9999 - day, END_OF_9999);
    assert_eq!(outcome_at(END_OF_9999 - 10, &last), Ok(()));
    // One second more is not a time of any year: refused by its own claim, whatever the clock says.
    assert_eq!(outcome(&times(NOW - 10, END_OF_9999 + 1)), Err(E::BadExp));
    assert_eq!(outcome(&times(END_OF_9999 + 1, NOW + 3590)), Err(E::BadIat));
    assert_eq!(outcome(&set("nbf", json!(END_OF_9999 + 1))), Err(E::BadNbf));
    // The last second itself is a time, and in the future: refused for that, not for being a number.
    assert_eq!(
        outcome(&times(END_OF_9999, END_OF_9999)),
        Err(E::IssuedInFuture)
    );
    assert_eq!(
        outcome(&set("nbf", json!(END_OF_9999))),
        Err(E::NotYetValid)
    );
}

#[test]
fn a_clock_at_the_edge_of_the_range_does_not_wrap_around() {
    // `now` is the caller's number: a leeway added to it must not overflow into a time near zero that would let a
    // token that is far in the future pass.
    let a = key_a();
    let jwks = jwks_of(&[a]);
    let t = good(a);
    for now in [
        u64::MAX,
        u64::MAX - 1,
        u64::MAX - LEEWAY_SECS,
        u64::MAX - LEEWAY_SECS + 1,
    ] {
        let expect = Expect::new(ISS, AUD, now, DAY).unwrap();
        let outcome = verify(&t, &jwks, &Accept::access_token(), &expect);
        assert_eq!(outcome.unwrap_err(), E::Expired, "now {now}");
    }
    let future = times(END_OF_9999 - 10, END_OF_9999);
    for now in [0, 1, LEEWAY_SECS - 1] {
        assert_eq!(
            outcome_at(now, &future),
            Err(E::IssuedInFuture),
            "now {now}"
        );
    }
    // At a clock that has not reached the leeway yet a token of the epoch is not made good by a subtraction that wraps.
    assert_eq!(outcome_at(0, &times(0, 10)), Ok(()));
    assert_eq!(outcome_at(1_000, &times(0, 10)), Err(E::Expired));
}

#[test]
fn exp_is_checked_with_a_leeway_of_sixty_seconds() {
    assert_eq!(LEEWAY_SECS, 60);
    let exp = |at: u64| times(at - 100, at);
    assert_eq!(outcome(&exp(NOW + 1)), Ok(()));
    assert_eq!(outcome(&exp(NOW)), Ok(()));
    assert_eq!(outcome(&exp(NOW - 59)), Ok(()));
    assert_eq!(
        outcome(&exp(NOW - 60)),
        Err(E::Expired),
        "good until exp plus the leeway, not at it"
    );
    assert_eq!(outcome(&exp(NOW - 61)), Err(E::Expired));
    assert_eq!(outcome(&exp(NOW - 3600)), Err(E::Expired));
}

#[test]
fn nbf_and_iat_are_checked_with_the_same_leeway() {
    assert_eq!(outcome(&set("nbf", json!(NOW))), Ok(()));
    assert_eq!(outcome(&set("nbf", json!(NOW + 60))), Ok(()));
    assert_eq!(outcome(&set("nbf", json!(NOW + 61))), Err(E::NotYetValid));
    assert_eq!(outcome(&set("nbf", json!(NOW + 7200))), Err(E::NotYetValid));
    assert_eq!(
        outcome(&set("nbf", json!(1))),
        Ok(()),
        "nbf long past is no reason to refuse"
    );
    let at = |iat: u64| times(iat, iat + 3600);
    assert_eq!(outcome(&at(NOW + 60)), Ok(()));
    assert_eq!(outcome(&at(NOW + 61)), Err(E::IssuedInFuture));
    assert_eq!(outcome(&at(NOW + 7200)), Err(E::IssuedInFuture));
}

#[test]
fn a_token_that_ends_before_it_begins_is_refused() {
    assert_eq!(outcome(&times(NOW - 10, NOW - 10)), Err(E::BadExp));
    assert_eq!(outcome(&times(NOW - 10, NOW - 11)), Err(E::BadExp));
    assert_eq!(outcome(&times(NOW + 30, NOW + 20)), Err(E::BadExp));
    assert_eq!(outcome(&times(NOW + 50, NOW + 50)), Err(E::BadExp));
    assert_eq!(
        outcome(&times(NOW - 10, NOW - 9)),
        Ok(()),
        "one second of life, still inside the leeway"
    );
}

#[test]
fn the_lifetime_is_capped_by_the_caller() {
    let a = key_a();
    let jwks = jwks_of(&[a]);
    let life = |secs: u64| times(NOW - 10, NOW - 10 + secs);
    let check = |cap: u64, payload: &Value| {
        let expect = Expect::new(ISS, AUD, NOW, cap).unwrap();
        verify(
            &token(a, &header_of(a), payload),
            &jwks,
            &Accept::access_token(),
            &expect,
        )
        .map(|_| ())
    };
    assert_eq!(check(DAY, &life(DAY)), Ok(()));
    assert_eq!(check(DAY, &life(DAY + 1)), Err(E::LifetimeTooLong));
    assert_eq!(check(DAY, &life(30 * DAY)), Err(E::LifetimeTooLong));
    assert_eq!(check(3600, &life(3600)), Ok(()));
    assert_eq!(
        check(3600, &life(3601)),
        Err(E::LifetimeTooLong),
        "the cap is the caller's, not a constant"
    );
    assert_eq!(check(0, &life(1)), Err(E::LifetimeTooLong));
    // The cap counts from `iat` to `exp`, not from the clock: a token issued long ago and still good is not capped by it.
    assert_eq!(check(100, &times(NOW - 90, NOW + 10)), Ok(()));
    assert_eq!(check(u64::MAX, &life(30 * DAY)), Ok(()));
}

#[test]
fn nbf_is_before_exp() {
    // `exp` is at the clock plus 30 and `nbf` stays within the leeway of the clock, so only their order is in question.
    let (iat, exp) = (NOW - 100, NOW + 30);
    let check = |nbf: u64| {
        outcome(&with(|c| {
            c.insert("iat".into(), json!(iat));
            c.insert("exp".into(), json!(exp));
            c.insert("nbf".into(), json!(nbf));
        }))
    };
    assert_eq!(check(exp - 1), Ok(()));
    assert_eq!(
        check(exp),
        Err(E::BadNbf),
        "a token that begins when it ends is never valid"
    );
    assert_eq!(check(exp + 1), Err(E::BadNbf));
    assert_eq!(check(NOW + 60), Err(E::BadNbf));
    // A token that ended before its `nbf`, both inside the leeway: the clock alone would let it through.
    let ended = with(|c| {
        c.insert("iat".into(), json!(NOW - 100));
        c.insert("exp".into(), json!(NOW - 30));
        c.insert("nbf".into(), json!(NOW + 30));
    });
    assert_eq!(outcome(&ended), Err(E::BadNbf));
    // And one that began long ago and ends later is the ordinary case.
    assert_eq!(check(NOW - 90), Ok(()));
}
