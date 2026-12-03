//! The ID token (ADR-0022, slice 5b): what a token must say to be the answer to this login and no other, on top of the
//! signature and claim rules of 5a. Every case is signed with a good key and changes one thing, so the rule under test
//! is the one that refuses it. The named negative cases of the 5a review are here: an access token and a logout token
//! are not ID tokens.

// Under WASM these tests run through wasm-bindgen-test (`just wasm-test`), from the same source as the native run.
#[cfg(target_arch = "wasm32")]
use wasm_bindgen_test::wasm_bindgen_test as test;

mod common;

use common::id::*;
use common::login::*;
use common::*;
use meldframe_oidc::{
    IdTokenError as E, IdTokenRules, MAX_ID_TOKEN_LIFETIME_SECS, VerifyError as V, verify_id_token,
};
use serde_json::{Value, json};

#[test]
fn the_good_id_token_is_read() {
    let a = key_a();
    let t = token(a, &header(Some("JWT")), &id_claims());
    let r = rules(ID_NOW, MAX_ID_TOKEN_LIFETIME_SECS);
    let id = verify_id_token(&t, &jwks_of(&[a]), &redeemed(), &r).unwrap();
    assert_eq!(
        (id.subject(), id.sid(), id.kid()),
        ("gh_subject", Some("sid-1"), "kid-a")
    );
    assert_eq!(id.claims().str("nonce"), Some(NONCE));
    // `typ` absent is taken too, and so is a token with no `sid`.
    assert_eq!(check_with(&header(None), &id_claims(), ID_NOW), Ok(()));
    assert_eq!(check(&without("sid")), Ok(()));
    let id = verify_id_token(
        &token(a, &header(None), &without("sid")),
        &jwks_of(&[a]),
        &redeemed(),
        &r,
    )
    .unwrap();
    assert_eq!(id.sid(), None);
}

#[test]
fn an_access_token_is_refused_as_an_id_token_no_nonce() {
    let access = |aud: Value| {
        json!({"iss": ISS, "aud": aud, "sub": "gh_subject", "iat": T0 + 5, "exp": T0 + 3605,
               "jti": "j1", "scope": "openid offline_access", "client_id": CLIENT})
    };
    // The header says so: `at+jwt` is not an ID token's `typ`.
    let h = header(Some("at+jwt"));
    assert_eq!(
        check_with(&h, &access(json!(CLIENT)), ID_NOW),
        token_refused(V::BadTyp)
    );
    // An access token made for another resource names the wrong audience.
    assert_eq!(check(&access(json!(AUD))), token_refused(V::BadAudience));
    // One that also names the client, with `typ` absent or `JWT`: no nonce, no ID token.
    for typ in [None, Some("JWT")] {
        for aud in [json!(CLIENT), json!([CLIENT]), json!([AUD, CLIENT])] {
            let r = check_with(&header(typ), &access(aud.clone()), ID_NOW);
            assert_eq!(r, Err(E::NonceMissing), "{typ:?} {aud}");
        }
    }
}

#[test]
fn a_logout_token_is_refused_as_an_id_token() {
    let logout = |nonce: Option<Value>| {
        let mut c = json!({"iss": ISS, "aud": CLIENT, "sub": "gh_subject", "sid": "sid-1",
            "iat": T0 + 5, "exp": T0 + 125, "jti": "j-logout", "events": {EVENT: {}}});
        if let Some(n) = nonce {
            c["nonce"] = n;
        }
        c
    };
    // By its `typ`.
    let h = header(Some("logout+jwt"));
    assert_eq!(
        check_with(&h, &logout(None), ID_NOW),
        token_refused(V::BadTyp)
    );
    // With a `typ` the check takes, or none: by its `events`, which no ID token carries.
    for typ in [None, Some("JWT")] {
        assert_eq!(
            check_with(&header(typ), &logout(None), ID_NOW),
            Err(E::NotAnIdToken),
            "{typ:?}"
        );
    }
    // Even with the right nonce, and whatever `events` holds.
    for events in [
        json!({EVENT: {}}),
        json!({}),
        json!(null),
        json!([]),
        json!("x"),
        json!(0),
    ] {
        let payload = with_claim("events", events.clone());
        assert_eq!(check(&payload), Err(E::NotAnIdToken), "{events}");
    }
    assert_eq!(
        check(&with_claim("events", json!(null))),
        Err(E::NotAnIdToken)
    );
}

#[test]
fn the_nonce_is_the_one_of_this_attempt() {
    assert_eq!(check(&without("nonce")), Err(E::NonceMissing));
    for not_a_string in [
        json!(null),
        json!(0),
        json!(1.5),
        json!(true),
        json!([NONCE]),
        json!({"n": NONCE}),
    ] {
        let r = check(&with_claim("nonce", not_a_string.clone()));
        assert_eq!(r, Err(E::NonceInvalid), "{not_a_string}");
    }
    let upper = NONCE.to_uppercase();
    let shorter = &NONCE[..42];
    let longer = format!("{NONCE}A");
    let spaced = format!(" {NONCE}");
    let ended = format!("{NONCE}\n");
    for wrong in [
        "", " ", "x", &upper, shorter, &longer, &spaced, &ended,
        // The other two secrets of the same attempt, and the state of a callback.
        VERIFIER, STATE, CHALLENGE,
    ] {
        assert_eq!(
            check(&with_claim("nonce", json!(wrong))),
            Err(E::NonceMismatch),
            "{wrong:?}"
        );
    }
    // The nonce of another attempt is wrong for this one: a token cannot be replayed into another login.
    let mut other = entropy();
    other[40] ^= 0xff;
    let other = meldframe_oidc::Attempt::begin(&other, T0).unwrap();
    assert_ne!(other.nonce(), NONCE);
    assert_eq!(
        check(&with_claim("nonce", json!(other.nonce()))),
        Err(E::NonceMismatch)
    );
}

#[test]
fn a_nonce_named_twice_is_not_read() {
    let a = key_a();
    let text = format!(
        r#"{{"iss":"{ISS}","aud":"{CLIENT}","sub":"s","iat":{},"exp":{},"nonce":"{NONCE}","nonce":"other"}}"#,
        T0 + 5,
        T0 + 3605
    );
    let h = header(Some("JWT")).to_string();
    let t = token_raw(a, h.as_bytes(), text.as_bytes());
    let r = rules(ID_NOW, MAX_ID_TOKEN_LIFETIME_SECS);
    let got = verify_id_token(&t, &jwks_of(&[a]), &redeemed(), &r).map(|_| ());
    assert_eq!(got, token_refused(V::Malformed));
}

#[test]
fn the_audience_holds_the_client_and_a_second_one_needs_azp() {
    let ok = |aud: Value, azp: Option<Value>| {
        let mut p = with_claim("aud", aud);
        if let Some(azp) = azp {
            p["azp"] = azp;
        }
        check(&p)
    };
    // One audience: `azp` may be left out, and when it is there it is the client.
    assert_eq!(ok(json!(CLIENT), None), Ok(()));
    assert_eq!(ok(json!([CLIENT]), None), Ok(()));
    assert_eq!(ok(json!(CLIENT), Some(json!(CLIENT))), Ok(()));
    for azp in [
        json!("other"),
        json!(""),
        json!(null),
        json!(7),
        json!([CLIENT]),
        json!(CLIENT.to_uppercase()),
    ] {
        assert_eq!(
            ok(json!(CLIENT), Some(azp.clone())),
            Err(E::AzpMismatch),
            "{azp}"
        );
    }
    // Several: `azp` is required and is the client, wherever the client stands in the list.
    for aud in [
        json!([CLIENT, "other"]),
        json!(["other", CLIENT]),
        json!([CLIENT, CLIENT]),
    ] {
        assert_eq!(ok(aud.clone(), None), Err(E::AzpMissing), "{aud}");
        assert_eq!(ok(aud.clone(), Some(json!(CLIENT))), Ok(()), "{aud}");
        for azp in [
            json!("other"),
            json!(""),
            json!(null),
            json!(["other", CLIENT]),
        ] {
            assert_eq!(
                ok(aud.clone(), Some(azp.clone())),
                Err(E::AzpMismatch),
                "{aud} {azp}"
            );
        }
    }
    // The audience has to hold the client at all, `azp` or not.
    for aud in [
        json!("other"),
        json!(["other"]),
        json!([]),
        json!(""),
        json!(CLIENT.to_uppercase()),
        json!(null),
        json!(1),
        json!([CLIENT, 1]),
    ] {
        let r = ok(aud.clone(), Some(json!(CLIENT)));
        assert_eq!(r, token_refused(V::BadAudience), "{aud}");
    }
    assert_eq!(check(&without("aud")), token_refused(V::BadAudience));
}

#[test]
fn the_issuer_is_the_discovered_one() {
    for iss in [
        json!("https://gatehouse.example/"),
        json!("https://evil.example"),
        json!(""),
        json!(null),
        json!(["https://gatehouse.example"]),
    ] {
        assert_eq!(
            check(&with_claim("iss", iss.clone())),
            token_refused(V::BadIssuer),
            "{iss}"
        );
    }
    assert_eq!(check(&without("iss")), token_refused(V::BadIssuer));
}

#[test]
fn the_times_hold_to_the_second_with_the_leeway_and_the_cap_of_an_id_token() {
    let p = |iat: u64, exp: u64| {
        changed(|c| {
            c.insert("iat".into(), json!(iat));
            c.insert("exp".into(), json!(exp));
        })
    };
    let at = |now: u64, payload: &Value| check_with(&header(Some("JWT")), payload, now);
    let (iat, exp) = (T0 + 5, T0 + 5 + 3600);
    assert_eq!(at(exp + 59, &p(iat, exp)), Ok(()));
    assert_eq!(at(exp + 60, &p(iat, exp)), token_refused(V::Expired));
    assert_eq!(at(iat - 60, &p(iat, exp)), Ok(()));
    assert_eq!(at(iat - 61, &p(iat, exp)), token_refused(V::IssuedInFuture));
    // A token that is not valid yet.
    let nbf = with_claim("nbf", json!(ID_NOW + 61));
    assert_eq!(check(&nbf), token_refused(V::NotYetValid));
    assert_eq!(check(&with_claim("nbf", json!(ID_NOW + 60))), Ok(()));
    // The cap: an hour, `exp - iat`. The constant is the one the module says.
    assert_eq!(MAX_ID_TOKEN_LIFETIME_SECS, 3600);
    assert_eq!(
        at(ID_NOW, &p(iat, iat + 3601)),
        token_refused(V::LifetimeTooLong)
    );
    assert_eq!(at(ID_NOW, &p(iat, iat + 3600)), Ok(()));
    assert_eq!(at(ID_NOW, &without("exp")), token_refused(V::BadExp));
    assert_eq!(at(ID_NOW, &without("iat")), token_refused(V::BadIat));
    // The caller's cap is the cap: a longer one allows a longer life, a shorter one refuses an hour.
    let a = key_a();
    let t = token(a, &header(Some("JWT")), &p(iat, iat + 7200));
    let long = verify_id_token(&t, &jwks_of(&[a]), &redeemed(), &rules(ID_NOW, 7200));
    assert!(long.is_ok());
    let t = token(a, &header(Some("JWT")), &id_claims());
    let short = verify_id_token(&t, &jwks_of(&[a]), &redeemed(), &rules(ID_NOW, 600));
    assert_eq!(short.map(|_| ()), token_refused(V::LifetimeTooLong));
}

#[test]
fn a_token_issued_before_the_attempt_began_is_not_its_answer() {
    let at = |iat: u64| {
        let p = changed(|c| {
            c.insert("iat".into(), json!(iat));
            c.insert("exp".into(), json!(iat + 3600));
        });
        check(&p)
    };
    assert_eq!(at(T0 - 60), Ok(()));
    assert_eq!(at(T0 - 61), Err(E::NotForThisAttempt));
    assert_eq!(at(T0 - 3000), Err(E::NotForThisAttempt));
    assert_eq!(at(T0), Ok(()));
}

#[test]
fn the_subject_is_there_and_not_empty() {
    assert_eq!(check(&without("sub")), Err(E::SubjectMissing));
    assert_eq!(check(&with_claim("sub", json!(""))), Err(E::SubjectMissing));
    for bad in [json!(null), json!(7), json!(["s"]), json!("x".repeat(256))] {
        assert_eq!(
            check(&with_claim("sub", bad.clone())),
            token_refused(V::BadSubject),
            "{bad}"
        );
    }
    assert_eq!(check(&with_claim("sub", json!("x".repeat(255)))), Ok(()));
}

#[test]
fn the_gatehouse_session_id_is_a_short_string_when_there() {
    for bad in [
        json!(""),
        json!(null),
        json!(7),
        json!(["s"]),
        json!({}),
        json!("x".repeat(256)),
    ] {
        assert_eq!(
            check(&with_claim("sid", bad.clone())),
            Err(E::SidInvalid),
            "{bad}"
        );
    }
    assert_eq!(check(&with_claim("sid", json!("x".repeat(255)))), Ok(()));
}

#[test]
fn the_header_of_an_id_token_is_jwt_or_nothing() {
    for (typ, ok) in [
        (None, true),
        (Some("JWT"), true),
        (Some("at+jwt"), false),
        (Some("logout+jwt"), false),
        (Some("jwt"), false),
        (Some("JWT "), false),
        (Some("application/jwt"), false),
        (Some(""), false),
    ] {
        let r = check_with(&header(typ), &id_claims(), ID_NOW);
        let want = if ok { Ok(()) } else { token_refused(V::BadTyp) };
        assert_eq!(r, want, "{typ:?}");
    }
}

#[test]
fn an_id_token_may_be_larger_than_an_access_token_but_only_to_8_kib() {
    // An access token is capped at 4 KiB; an ID token carries profile claims and may be up to 8 KiB.
    let big = |bytes: usize| with_claim("name", json!("n".repeat(bytes)));
    let size = |p: &Value| token(key_a(), &header(Some("JWT")), p).len();
    assert!(size(&big(3500)) > 4096 && size(&big(3500)) < 8192);
    assert_eq!(check(&big(3500)), Ok(()));
    assert!(size(&big(6200)) > 8192);
    assert_eq!(check(&big(6200)), token_refused(V::TooLong));
}

#[test]
fn the_signature_rules_of_5a_still_hold_for_an_id_token() {
    let a = key_a();
    let r = rules(ID_NOW, MAX_ID_TOKEN_LIFETIME_SECS);
    let run = |t: &str| verify_id_token(t, &jwks_of(&[a]), &redeemed(), &r).map(|_| ());
    // Signed by another key under the first key's `kid`.
    let forged = token(key_b(), &header(Some("JWT")), &id_claims());
    assert_eq!(run(&forged), token_refused(V::BadSignature));
    // `alg: none` and an HMAC `alg`, with a signature that is not the key's.
    for alg in ["none", "HS256", "RS384", "rs256"] {
        let h = json!({"alg": alg, "typ": "JWT", "kid": "kid-a"});
        let t = token_raw(
            a,
            h.to_string().as_bytes(),
            id_claims().to_string().as_bytes(),
        );
        assert_eq!(run(&t), token_refused(V::BadAlg), "{alg}");
    }
    // A token with no signature part at all.
    let unsigned = format!("{}.{}.", seg(&header(Some("JWT"))), seg(&id_claims()));
    assert_eq!(run(&unsigned), token_refused(V::Malformed));
    // Nothing of the claims is judged before the signature: a bad nonce on a forged token says "signature".
    let forged = token(key_b(), &header(Some("JWT")), &without("nonce"));
    assert_eq!(run(&forged), token_refused(V::BadSignature));
}

#[test]
fn the_codes_are_stable_and_all_end_on_the_token_page() {
    for (e, code) in [
        (E::NotAnIdToken, "id_token_events_present"),
        (E::NonceMissing, "id_token_nonce_missing"),
        (E::NonceInvalid, "id_token_nonce_invalid"),
        (E::NonceMismatch, "id_token_nonce_mismatch"),
        (E::AzpMissing, "id_token_azp_missing"),
        (E::AzpMismatch, "id_token_azp_mismatch"),
        (E::SubjectMissing, "id_token_sub_missing"),
        (E::SidInvalid, "id_token_sid_invalid"),
        (E::NotForThisAttempt, "id_token_before_attempt"),
        (E::Token(V::BadSignature), "signature_invalid"),
        (E::Token(V::BadAudience), "audience_mismatch"),
    ] {
        assert_eq!((e.code(), e.to_string().as_str()), (code, code));
        assert_eq!(e.login_error(), "token");
    }
}

#[test]
fn a_setting_that_is_empty_is_no_rule() {
    use meldframe_oidc::ConfigError;
    assert_eq!(
        IdTokenRules::new("", CLIENT, ID_NOW, 3600).unwrap_err(),
        ConfigError::EmptyIssuer
    );
    assert_eq!(
        IdTokenRules::new(ISS, "", ID_NOW, 3600).unwrap_err(),
        ConfigError::EmptyAudience
    );
}

#[test]
fn nothing_of_a_token_reaches_a_log_line() {
    let a = key_a();
    let t = token(a, &header(Some("JWT")), &id_claims());
    let r = rules(ID_NOW, MAX_ID_TOKEN_LIFETIME_SECS);
    let id = verify_id_token(&t, &jwks_of(&[a]), &redeemed(), &r).unwrap();
    let text = format!("{id:?}");
    for secret in ["gh_subject", "sid-1", NONCE] {
        assert!(!text.contains(secret), "{text}");
    }
}
