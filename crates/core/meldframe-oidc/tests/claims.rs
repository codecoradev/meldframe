//! The hostile corpus, second half (ADR-0022, slice 5a-2): the claims of a token whose signature is good, except the
//! times (`claims_time.rs`). Every case is signed with a good key, so that the one claim under test is the one that
//! refuses it.

// Under WASM these tests run through wasm-bindgen-test (`just wasm-test`), from the same source as the native run.
#[cfg(target_arch = "wasm32")]
use wasm_bindgen_test::wasm_bindgen_test as test;

mod common;

use common::*;
use meldframe_oidc::{Accept, ConfigError, Expect, VerifyError as E, verify};
use serde_json::{Value, json};

#[test]
fn the_good_claims_are_read() {
    let verified = verify_all(&good(key_a()), &jwks_of(&[key_a()])).unwrap();
    assert_eq!(verified.kid, "kid-a");
    let claims = verified.claims;
    assert_eq!(
        (claims.issuer(), claims.subject()),
        (ISS, Some("gh_subject"))
    );
    assert_eq!(claims.audience(), [AUD]);
    assert_eq!(
        (claims.issued_at(), claims.expires_at(), claims.not_before()),
        (NOW - 10, NOW + 3590, None)
    );
    // The claims of a later slice are read by name from the strict reader's own object.
    assert_eq!(claims.str("scope"), Some("openid offline_access"));
    assert_eq!(claims.get("jti"), Some(&json!("j1")));
    assert_eq!(claims.raw().len(), 7);
    assert!(claims.get("missing").is_none() && claims.str("iat").is_none());
}

#[test]
fn a_token_with_all_its_optional_claims_is_read() {
    let payload = set("nbf", json!(NOW - 5));
    let claims = verify_all(
        &token(key_a(), &header_of(key_a()), &payload),
        &jwks_of(&[key_a()]),
    )
    .unwrap()
    .claims;
    assert_eq!(claims.not_before(), Some(NOW - 5));
}

#[test]
fn the_signature_alone_is_a_proof_the_claims_cannot_skip() {
    // `verify_signature` answers the key and the bytes and reads no claim: a token that would be refused for every
    // claim still passes it, and `verify` is what refuses it.
    let a = key_a();
    let jwks = jwks_of(&[a]);
    let t = token(a, &header_of(a), &set("iss", json!("x")));
    let signed = meldframe_oidc::verify_signature(&t, &jwks, &Accept::access_token()).unwrap();
    assert_eq!(signed.kid(), "kid-a");
    assert_eq!(verify_all(&t, &jwks).unwrap_err(), E::BadIssuer);
    // A verified token under a clock a day later is expired, from the same bytes.
    let late = Expect::new(ISS, AUD, NOW + DAY, DAY).unwrap();
    let good = good(a);
    let outcome = verify(&good, &jwks, &Accept::access_token(), &late);
    assert_eq!(outcome.unwrap_err(), E::Expired);
}

#[test]
fn an_empty_issuer_or_audience_is_no_configuration() {
    assert_eq!(
        Expect::new("", AUD, NOW, DAY).unwrap_err(),
        ConfigError::EmptyIssuer
    );
    assert_eq!(
        Expect::new(ISS, "", NOW, DAY).unwrap_err(),
        ConfigError::EmptyAudience
    );
    assert_eq!(
        Expect::new("", "", NOW, DAY).unwrap_err(),
        ConfigError::EmptyIssuer
    );
    assert!(Expect::new(ISS, AUD, NOW, DAY).is_ok());
    for (error, code, words) in [
        (
            ConfigError::EmptyIssuer,
            "expected_issuer_empty",
            "the expected issuer is empty",
        ),
        (
            ConfigError::EmptyAudience,
            "expected_audience_empty",
            "the expected audience is empty",
        ),
    ] {
        assert_eq!((error.code(), error.to_string()), (code, words.to_string()));
    }
    // So a token that says `"iss": ""` and `"aud": ""` cannot be taken by a verifier that was never told either: there
    // is no `Expect` to hand it, and with the real one it is refused.
    let empty = with(|c| {
        c.insert("iss".into(), json!(""));
        c.insert("aud".into(), json!(""));
    });
    assert_eq!(outcome(&empty), Err(E::BadIssuer));
}

#[test]
fn the_claims_are_judged_in_a_fixed_order() {
    // Each token is also expired; the first rule that fails is the one answered.
    let expired = |change: &dyn Fn(&mut serde_json::Map<String, Value>)| {
        outcome(&with(|c| {
            c.insert("iat".into(), json!(NOW - 7200));
            c.insert("exp".into(), json!(NOW - 3600));
            change(c);
        }))
    };
    assert_eq!(expired(&|_| ()), Err(E::Expired));
    assert_eq!(
        expired(&|c| _ = c.insert("iss".into(), json!("x"))),
        Err(E::BadIssuer)
    );
    assert_eq!(
        expired(&|c| {
            c.insert("iss".into(), json!("x"));
            c.insert("aud".into(), json!("x"));
        }),
        Err(E::BadIssuer)
    );
    assert_eq!(
        expired(&|c| _ = c.insert("aud".into(), json!("x"))),
        Err(E::BadAudience)
    );
    assert_eq!(
        expired(&|c| _ = c.insert("sub".into(), json!(1))),
        Err(E::BadSubject)
    );
    assert_eq!(
        expired(&|c| _ = c.remove("iat")),
        Err(E::BadIat),
        "a time that is not one comes before the clock"
    );
}

#[test]
fn an_empty_subject_is_accepted_at_this_layer() {
    // `sub` is optional here and any string of at most 255 bytes is one: that a person has a subject at all is for the
    // slice that maps it to one (ADR-0022, slice 6), and pinned so that a change of this rule is a decision.
    let claims = outcome(&set("sub", json!("")));
    assert_eq!(claims, Ok(()));
    let a = key_a();
    let t = token(a, &header_of(a), &set("sub", json!("")));
    assert_eq!(
        verify_all(&t, &jwks_of(&[a])).unwrap().claims.subject(),
        Some("")
    );
}

#[test]
fn the_debug_text_names_no_claim_value() {
    let payload = with(|c| {
        c.insert("sub".into(), json!("secret-subject-value"));
        c.insert("scope".into(), json!("secret-scope-value"));
    });
    let a = key_a();
    let t = token(a, &header_of(a), &payload);
    let verified = verify_all(&t, &jwks_of(&[a])).unwrap();
    let text = format!("{verified:?}");
    for value in ["secret-subject-value", "secret-scope-value", ISS, AUD, "j1"] {
        assert!(!text.contains(value), "{value} in {text}");
    }
}

#[test]
fn the_issuer_is_the_configured_one_exactly() {
    for iss in [
        json!("https://gatehouse.example/"),
        json!("https://Gatehouse.example"),
        json!("http://gatehouse.example"),
        json!("https://gatehouse.example "),
        json!(""),
        json!(null),
        json!(["https://gatehouse.example"]),
        json!(1),
    ] {
        assert_eq!(
            outcome(&set("iss", iss.clone())),
            Err(E::BadIssuer),
            "iss {iss}"
        );
    }
    assert_eq!(outcome(&drop_claim("iss")), Err(E::BadIssuer));
}

#[test]
fn the_audience_contains_the_resource() {
    assert_eq!(outcome(&set("aud", json!([AUD]))), Ok(()));
    assert_eq!(
        outcome(&set("aud", json!(["https://other.example", AUD]))),
        Ok(())
    );
    for aud in [
        json!("https://meldframe.example/mcp2"),
        json!("https://meldframe.example/mc"),
        json!("https://meldframe.example/mcp/"),
        json!("https://meldframe.example"),
        json!("https://Meldframe.example/mcp"),
        json!(""),
        json!([]),
        json!(["https://other.example"]),
        json!([AUD, 1]),
        json!([AUD, null]),
        json!([[AUD]]),
        json!([{"aud": AUD}]),
        json!(1),
        json!(null),
        json!({"0": AUD}),
        json!(true),
    ] {
        assert_eq!(
            outcome(&set("aud", aud.clone())),
            Err(E::BadAudience),
            "aud {aud}"
        );
    }
    assert_eq!(outcome(&drop_claim("aud")), Err(E::BadAudience));
}

#[test]
fn a_token_meant_for_another_resource_is_refused_whatever_its_typ() {
    // `typ` absent and `JWT` are taken by `Accept`, so a token of another kind or for another resource is told apart by
    // `aud` (and by the claims of the later slices), not by `typ`.
    let a = key_a();
    let jwks = jwks_of(&[a]);
    for typ in [json!("JWT"), json!("at+jwt"), json!(null)] {
        let mut header = header_of(a);
        match typ {
            Value::Null => _ = header.as_object_mut().unwrap().remove("typ"),
            typ => _ = header.as_object_mut().unwrap().insert("typ".into(), typ),
        }
        let other = set("aud", json!("https://other.example/mcp"));
        assert_eq!(
            verify_all(&token(a, &header, &other), &jwks).unwrap_err(),
            E::BadAudience
        );
        assert!(verify_all(&token(a, &header, &claims()), &jwks).is_ok());
    }
}

#[test]
fn sub_if_present_is_a_short_string() {
    for bad in [
        json!(1),
        json!(null),
        json!(["x"]),
        json!({"s": "x"}),
        json!("s".repeat(256)),
        json!("é".repeat(128)),
    ] {
        assert_eq!(
            outcome(&set("sub", bad.clone())),
            Err(E::BadSubject),
            "sub {bad}"
        );
    }
    assert_eq!(outcome(&set("sub", json!("s".repeat(255)))), Ok(()));
    assert_eq!(
        outcome(&set("sub", json!("é".repeat(127)))),
        Ok(()),
        "bytes, not characters: 254"
    );
    assert_eq!(
        outcome(&set("sub", json!("é".repeat(127) + "ab"))),
        Err(E::BadSubject),
        "256 bytes"
    );
    assert_eq!(
        outcome(&drop_claim("sub")),
        Ok(()),
        "a token with no subject is the caller's to refuse"
    );
}

#[test]
fn a_claim_that_appears_twice_is_refused() {
    let (iat, good_exp, stale) = (NOW - 10, NOW + 3590, NOW - 3600);
    // The same `exp` twice, in both orders: a parser that keeps the first and one that keeps the last disagree.
    let two = |first: u64, second: u64| {
        format!(r#"{{"iss":"{ISS}","aud":"{AUD}","iat":{iat},"exp":{first},"exp":{second}}}"#)
    };
    assert_eq!(
        raw_outcome(two(good_exp, stale).as_bytes()),
        Err(E::Malformed)
    );
    assert_eq!(
        raw_outcome(two(stale, good_exp).as_bytes()),
        Err(E::Malformed)
    );
    assert_eq!(
        raw_outcome(two(good_exp, good_exp).as_bytes()),
        Err(E::Malformed),
        "even the same value twice"
    );
    let aud =
        format!(r#"{{"iss":"{ISS}","aud":"other","aud":"{AUD}","iat":{iat},"exp":{good_exp}}}"#);
    assert_eq!(raw_outcome(aud.as_bytes()), Err(E::Malformed));
    let iss =
        format!(r#"{{"iss":"other","iss":"{ISS}","aud":"{AUD}","iat":{iat},"exp":{good_exp}}}"#);
    assert_eq!(raw_outcome(iss.as_bytes()), Err(E::Malformed));
    let nested = text_with(r#","x":{"a":1,"a":2}"#);
    assert_eq!(
        raw_outcome(nested.as_bytes()),
        Err(E::Malformed),
        "a repeated member at any depth"
    );
    let in_list = text_with(r#","x":[{"a":1,"a":2}]"#);
    assert_eq!(raw_outcome(in_list.as_bytes()), Err(E::Malformed));
}

#[test]
fn a_name_written_with_escapes_is_the_same_name() {
    // `"\u0065xp"` is `exp`: the escaped and the plain spelling of one name are one member and so a repeat.
    let first = format!(
        r#"{{"iss":"{ISS}","aud":"{AUD}","iat":{},"exp":{}"#,
        NOW - 10,
        NOW + 3590
    );
    for spelled in [r#""\u0065xp""#, r#""ex\u0070""#, r#""\u0065\u0078\u0070""#] {
        let text = format!(r#"{first},{spelled}:{}}}"#, NOW - 3600);
        assert_eq!(raw_outcome(text.as_bytes()), Err(E::Malformed), "{spelled}");
    }
    // Escaped on its own it is `exp` and counts: a payload that only has the escaped name has an expiry.
    let only = format!(
        r#"{{"iss":"{ISS}","aud":"{AUD}","iat":{},"\u0065xp":{}}}"#,
        NOW - 10,
        NOW + 3590
    );
    assert_eq!(raw_outcome(only.as_bytes()), Ok(()));
    let only_stale = format!(
        r#"{{"iss":"{ISS}","aud":"{AUD}","iat":{},"\u0065xp":{}}}"#,
        NOW - 10,
        NOW - 3600
    );
    assert_eq!(raw_outcome(only_stale.as_bytes()), Err(E::Expired));
    // Another letter in the same position is another name, not a repeat.
    let near = text_with(r#","exP":1"#);
    assert_eq!(
        raw_outcome(near.as_bytes()),
        Ok(()),
        "names are case sensitive"
    );
}

#[test]
fn the_payload_is_one_json_object() {
    let deep = format!("{}{}", "[".repeat(1000), "]".repeat(1000));
    let deep_claim = text_with(&format!(r#","x":{deep}"#));
    let good_text = text_with("");
    let trailing = format!("{good_text} ");
    let twice = format!("{good_text}{good_text}");
    let garbage = format!("{good_text}x");
    for bytes in [
        &b"[]"[..],
        b"null",
        b"\"x\"",
        b"42",
        b"",
        b"{",
        b"{} {}",
        b"{\"iss\":\"\xff\"}",
        b"\xef\xbb\xbf{}",
        deep_claim.as_bytes(),
        twice.as_bytes(),
        garbage.as_bytes(),
    ] {
        assert_eq!(raw_outcome(bytes), Err(E::Malformed), "{bytes:?}");
    }
    // Whitespace after the one object is whitespace and not data.
    assert_eq!(raw_outcome(trailing.as_bytes()), Ok(()));
}

#[test]
fn the_header_is_judged_before_the_claims_and_the_signature_before_both() {
    let (a, b) = (key_a(), key_b());
    let jwks = jwks_of(&[a]);
    // A forged token with claims that would be refused must still be answered as a bad signature: an attacker learns
    // nothing about the claims from an unsigned token.
    let forged = token(b, &header_of(a), &set("exp", json!(1)));
    assert_eq!(verify_all(&forged, &jwks).unwrap_err(), E::BadSignature);
    let wrong_kid = json!({"alg": "RS256", "typ": "at+jwt", "kid": "kid-b"});
    let t = token(a, &wrong_kid, &set("iss", json!("x")));
    assert_eq!(verify_all(&t, &jwks).unwrap_err(), E::UnknownKid);
    let none = json!({"alg": "none", "kid": "kid-a"});
    assert_eq!(
        verify_all(&token(a, &none, &set("iss", json!("x"))), &jwks).unwrap_err(),
        E::BadAlg
    );
}

#[test]
fn the_codes_are_stable_and_say_nothing_of_the_token() {
    let codes = [
        (E::Malformed, "token_malformed"),
        (E::BadIssuer, "issuer_mismatch"),
        (E::BadAudience, "audience_mismatch"),
        (E::BadSubject, "sub_invalid"),
        (E::BadExp, "exp_invalid"),
        (E::BadIat, "iat_invalid"),
        (E::BadNbf, "nbf_invalid"),
        (E::Expired, "token_expired"),
        (E::NotYetValid, "token_not_yet_valid"),
        (E::IssuedInFuture, "token_issued_in_future"),
        (E::LifetimeTooLong, "lifetime_too_long"),
    ];
    for (error, code) in codes {
        assert_eq!((error.code(), error.to_string()), (code, code.to_string()));
    }
    // The refusal of a hostile value does not carry the value.
    let hostile = "hostile-value-\u{202e}";
    let error = outcome(&set("iss", json!(hostile))).unwrap_err();
    assert!(!format!("{error:?} {error}").contains("hostile"));
}
