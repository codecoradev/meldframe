//! The access token (ADR-0022, slice 6): what a token must say to be a credential for this resource, on top of the
//! signature and claim rules of 5a. Every case is signed with a good key and changes one thing, so the rule under test
//! is the one that refuses it. The named negative cases of the 5a review are here: an ID token and a logout token are
//! not access tokens.

// Under WASM these tests run through wasm-bindgen-test (`just wasm-test`), from the same source as the native run.
#[cfg(target_arch = "wasm32")]
use wasm_bindgen_test::wasm_bindgen_test as test;

mod common;

use common::access::*;
use common::id::EVENT;
use common::*;
use meldframe_oidc::{
    AccessError as E, AccessRules, JtiError, MAX_LIFETIME_SECS, TierMode, TierSet, VerifyError as V,
};
use serde_json::{Value, json};

fn token_refused(e: V) -> Result<(), E> {
    Err(E::Token(e))
}

#[test]
fn the_good_access_token_is_read() {
    let t = check_with(TierMode::Off, &access_claims()).unwrap();
    assert_eq!(
        (t.subject(), t.client_id(), t.jti(), t.kid()),
        ("gh_subject", CLIENT_ID, Some("j-1"), "kid-a")
    );
    // With the tiers off the `scope` is not read.
    assert!(t.scopes().is_empty());
    assert_eq!((t.issued_at(), t.expires_at()), (NOW - 10, NOW + 3590));
    assert_eq!(t.claimed_tiers(), TierSet::none());
    let t = check_with(TierMode::Required, &scope_of("openid meldframe:read")).unwrap();
    assert_eq!(t.scopes(), ["openid", "meldframe:read"]);
}

#[test]
fn the_header_type_is_at_jwt_jwt_or_nothing() {
    for typ in [None, Some("at+jwt"), Some("JWT")] {
        let r = check_full(TierMode::Off, &header_typ(typ), &access_claims(), NOW);
        assert!(r.is_ok(), "{typ:?}");
    }
    for typ in [
        "logout+jwt",
        "AT+JWT",
        "at+JWT",
        "jwt",
        "application/at+jwt",
        "at+jwt ",
        " at+jwt",
        "",
        "id+jwt",
    ] {
        let r = check_full(TierMode::Off, &header_typ(Some(typ)), &access_claims(), NOW);
        assert_eq!(r.map(|_| ()), token_refused(V::BadTyp), "{typ:?}");
    }
}

#[test]
fn an_id_token_is_refused_as_an_access_token() {
    let id = |aud: Value| {
        json!({"iss": ISS, "aud": aud, "sub": "gh_subject", "sid": "sid-1", "nonce": "n-1",
               "iat": NOW - 10, "exp": NOW + 3590, "auth_time": NOW - 20})
    };
    // An ID token made for the web client names the wrong audience, whatever its `typ` says.
    for typ in [None, Some("JWT")] {
        let r = check_full(
            TierMode::Off,
            &header_typ(typ),
            &id(json!("mf_web_client")),
            NOW,
        );
        assert_eq!(r.map(|_| ()), token_refused(V::BadAudience), "{typ:?}");
    }
    // The worst case: one that also names this resource. Its nonce says what it is, and `aud` alone does not decide.
    for aud in [json!(AUD), json!([AUD]), json!(["mf_web_client", AUD])] {
        for typ in [None, Some("JWT")] {
            let r = check_full(TierMode::Off, &header_typ(typ), &id(aud.clone()), NOW);
            assert_eq!(r.map(|_| ()), Err(E::NotAnAccessToken), "{typ:?} {aud}");
        }
    }
    // Even with every claim of an access token added, a nonce is the mark of an ID token.
    for nonce in [json!("n-1"), json!(null), json!(""), json!(7)] {
        let r = check(&with_claim("nonce", nonce.clone()));
        assert_eq!(r, Err(E::NotAnAccessToken), "{nonce}");
    }
}

#[test]
fn a_logout_token_is_refused_as_an_access_token() {
    let logout = |aud: Value| {
        json!({"iss": ISS, "aud": aud, "sub": "gh_subject", "sid": "sid-1", "jti": "j-logout",
               "iat": NOW - 10, "exp": NOW + 110, "events": {EVENT: {}}})
    };
    // By its `typ`, when it has the one the specification names.
    let r = check_full(
        TierMode::Off,
        &header_typ(Some("logout+jwt")),
        &logout(json!(AUD)),
        NOW,
    );
    assert_eq!(r.map(|_| ()), token_refused(V::BadTyp));
    // With a `typ` the check takes, or none: for the audience, and when it names this resource too, by `events`.
    for typ in [None, Some("JWT"), Some("at+jwt")] {
        let r = check_full(
            TierMode::Off,
            &header_typ(typ),
            &logout(json!("mf_web_client")),
            NOW,
        );
        assert_eq!(r.map(|_| ()), token_refused(V::BadAudience), "{typ:?}");
        let r = check_full(TierMode::Off, &header_typ(typ), &logout(json!([AUD])), NOW);
        assert_eq!(r.map(|_| ()), Err(E::NotAnAccessToken), "{typ:?}");
    }
    // Whatever `events` holds, even with the scope and the client of an access token beside it.
    for events in [
        json!({EVENT: {}}),
        json!({}),
        json!(null),
        json!([]),
        json!("x"),
    ] {
        let r = check(&with_claim("events", events.clone()));
        assert_eq!(r, Err(E::NotAnAccessToken), "{events}");
    }
}

#[test]
fn the_audience_is_this_resource_to_the_byte() {
    // A string or a list that holds it.
    for aud in [
        json!(AUD),
        json!([AUD]),
        json!(["other", AUD]),
        json!([AUD, "other"]),
    ] {
        assert_eq!(check(&with_claim("aud", aud.clone())), Ok(()), "{aud}");
    }
    let slash = format!("{AUD}/");
    let upper = AUD.to_uppercase();
    let child = format!("{AUD}/x");
    let dotted = format!("{AUD}.");
    for aud in [
        json!(slash),
        json!(upper),
        json!(child),
        json!(dotted),
        json!("https://meldframe.example"),
        json!("https://meldframe.example/"),
        json!("https://other.example/mcp"),
        json!("http://meldframe.example/mcp"),
        json!(""),
        json!(null),
        json!(7),
        json!([]),
        json!([slash]),
        json!([AUD, 7]),
        json!({"a": AUD}),
        json!(ISS),
    ] {
        let r = check(&with_claim("aud", aud.clone()));
        assert_eq!(r, token_refused(V::BadAudience), "{aud}");
    }
    assert_eq!(check(&without("aud")), token_refused(V::BadAudience));
}

#[test]
fn the_life_is_at_most_a_day_and_a_caller_may_only_shorten_it() {
    let life = |secs: u64| {
        changed(|c| {
            c.insert("iat".into(), json!(NOW - 10));
            c.insert("exp".into(), json!(NOW - 10 + secs));
        })
    };
    assert_eq!(check(&life(MAX_LIFETIME_SECS)), Ok(()));
    assert_eq!(
        check(&life(MAX_LIFETIME_SECS + 1)),
        token_refused(V::LifetimeTooLong)
    );
    // A token of an hour, judged under a cap of 59 minutes, 60 and 61 minutes.
    let a = key_a();
    let t = token(a, &header_typ(None), &life(3600));
    let resource = resource();
    let judge = |cap: u64| {
        let rules = AccessRules::new(ISS, &resource, NOW, TierMode::Off)
            .unwrap()
            .max_lifetime(cap);
        meldframe_oidc::verify_access_token(&t, &jwks_of(&[a]), &rules).map(|_| ())
    };
    assert_eq!(judge(3599), token_refused(V::LifetimeTooLong));
    assert_eq!(judge(3600), Ok(()));
    assert_eq!(judge(3601), Ok(()));
    assert_eq!(judge(0), token_refused(V::LifetimeTooLong));
    // A cap above a day is no cap above a day.
    let day_and_one = token(a, &header_typ(None), &life(MAX_LIFETIME_SECS + 1));
    let rules = AccessRules::new(ISS, &resource, NOW, TierMode::Off)
        .unwrap()
        .max_lifetime(u64::MAX);
    let r = meldframe_oidc::verify_access_token(&day_and_one, &jwks_of(&[a]), &rules);
    assert_eq!(r.map(|_| ()), token_refused(V::LifetimeTooLong));
}

#[test]
fn an_empty_issuer_is_no_configuration() {
    let resource = resource();
    let e = AccessRules::new("", &resource, NOW, TierMode::Off).unwrap_err();
    assert_eq!(e.code(), "expected_issuer_empty");
}

#[test]
fn the_subject_is_a_non_empty_string_of_at_most_255_bytes() {
    assert_eq!(check(&with_claim("sub", json!("s".repeat(255)))), Ok(()));
    assert_eq!(check(&with_claim("sub", json!("s"))), Ok(()));
    assert_eq!(check(&without("sub")), Err(E::SubjectMissing));
    assert_eq!(check(&with_claim("sub", json!(""))), Err(E::SubjectMissing));
    for sub in [
        json!(null),
        json!(7),
        json!(["s"]),
        json!({"s": 1}),
        json!(true),
    ] {
        assert_eq!(
            check(&with_claim("sub", sub.clone())),
            token_refused(V::BadSubject),
            "{sub}"
        );
    }
    let long = with_claim("sub", json!("s".repeat(256)));
    assert_eq!(check(&long), token_refused(V::BadSubject));
}

#[test]
fn the_client_is_client_id_or_azp_and_when_both_are_there_they_agree() {
    let both = |client: Value, azp: Value| {
        changed(|c| {
            c.insert("client_id".into(), client);
            c.insert("azp".into(), azp);
        })
    };
    let t = check_with(TierMode::Off, &access_claims()).unwrap();
    assert_eq!(t.client_id(), CLIENT_ID);
    // `azp` alone, and both alike.
    let azp_only = changed(|c| {
        c.remove("client_id");
        c.insert("azp".into(), json!("azp_client"));
    });
    assert_eq!(
        check_with(TierMode::Off, &azp_only).unwrap().client_id(),
        "azp_client"
    );
    let same = check_with(TierMode::Off, &both(json!(CLIENT_ID), json!(CLIENT_ID)));
    assert_eq!(same.unwrap().client_id(), CLIENT_ID);
    // A client id that is a metadata document address is a visible ASCII string like any other.
    let url = "https://claude.example/oauth/client-metadata.json";
    let r = check_with(TierMode::Off, &with_claim("client_id", json!(url)));
    assert_eq!(r.unwrap().client_id(), url);
    // Both, and different, in either order and by a letter's case.
    for (a, b) in [
        (CLIENT_ID, "other"),
        ("other", CLIENT_ID),
        (CLIENT_ID, "CLAUDE_CODE_CLIENT"),
        (CLIENT_ID, "claude_code_clien"),
    ] {
        let r = check(&both(json!(a), json!(b)));
        assert_eq!(r, Err(E::ClientMismatch), "{a:?} {b:?}");
    }
    // Neither.
    let neither = changed(|c| _ = c.remove("client_id"));
    assert_eq!(check(&neither), Err(E::ClientMissing));
    // One that is there and is not a plain client id is refused, whichever claim it is in, and does not fall back to
    // the other claim.
    let long = "c".repeat(2049);
    for bad in [
        json!(""),
        json!(null),
        json!(7),
        json!(["c"]),
        json!({"c": 1}),
        json!("two words"),
        json!("tab\there"),
        json!("line\nbreak"),
        json!("\u{7f}"),
        json!("caf\u{e9}"),
        json!("\u{202e}id"),
        json!(long),
    ] {
        assert_eq!(
            check(&with_claim("client_id", bad.clone())),
            Err(E::ClientInvalid),
            "{bad}"
        );
        assert_eq!(
            check(&both(json!(CLIENT_ID), bad.clone())),
            Err(E::ClientInvalid),
            "azp {bad}"
        );
    }
    let longest = "c".repeat(2048);
    assert_eq!(check(&with_claim("client_id", json!(longest))), Ok(()));
}

#[test]
fn the_jti_is_a_visible_ascii_string_of_1_to_255_bytes() {
    assert_eq!(check(&with_claim("jti", json!("j".repeat(255)))), Ok(()));
    assert_eq!(check(&with_claim("jti", json!("a1-B2_c3.d4:e5"))), Ok(()));
    // No `jti` at all is a token as Gatehouse issues it; the id is read when it is there and is never invented.
    assert_eq!(check(&without("jti")), Ok(()));
    assert_eq!(
        check_with(TierMode::Off, &without("jti")).unwrap().jti(),
        None
    );
    let long = "j".repeat(256);
    for bad in [
        json!(""),
        json!(null),
        json!(7),
        json!(["j"]),
        json!(long),
        json!("two words"),
        json!(" j"),
        json!("j "),
        json!("j\n"),
        json!("j\r\nSet-Cookie: x=y"),
        json!("j\u{0}"),
        json!("\u{200b}j"),
        json!("j\u{202e}"),
        json!("caf\u{e9}"),
    ] {
        assert_eq!(
            check(&with_claim("jti", bad.clone())),
            Err(E::Jti(JtiError::Invalid)),
            "{bad}"
        );
    }
}

#[test]
fn a_member_named_twice_is_not_read() {
    let a = key_a();
    for twice in [
        r#","scope":"openid","scope":"openid meldframe:delete""#,
        r#","client_id":"a","client_id":"b""#,
        r#","jti":"a","jti":"b""#,
    ] {
        let text = format!(
            r#"{{"iss":"{ISS}","aud":"{AUD}","sub":"s","iat":{},"exp":{},"client_id":"c","scope":"openid","jti":"j"{twice}}}"#,
            NOW - 10,
            NOW + 3590
        );
        let t = token_raw(a, header_typ(None).to_string().as_bytes(), text.as_bytes());
        let resource = resource();
        let rules = AccessRules::new(ISS, &resource, NOW, TierMode::Off).unwrap();
        let r = meldframe_oidc::verify_access_token(&t, &jwks_of(&[a]), &rules);
        assert_eq!(r.map(|_| ()), token_refused(V::Malformed), "{twice}");
    }
}

#[test]
fn what_5a_refuses_is_refused_here_with_its_own_word() {
    let a = key_a();
    let b = key_b();
    let good = access_claims();
    let resource = resource();
    let rules = AccessRules::new(ISS, &resource, NOW, TierMode::Off).unwrap();
    let judge = |t: &str, keys: &[&common::TestKey]| {
        meldframe_oidc::verify_access_token(t, &jwks_of(keys), &rules).map(|_| ())
    };
    // A signature by another key, an unknown `kid`, the algorithm `none`, a wrong issuer, and an expired token.
    let by_b = token(b, &json!({"alg": "RS256", "kid": "kid-a"}), &good);
    assert_eq!(judge(&by_b, &[a]), token_refused(V::BadSignature));
    let unknown = token(b, &json!({"alg": "RS256", "kid": "kid-b"}), &good);
    assert_eq!(judge(&unknown, &[a]), token_refused(V::UnknownKid));
    let none = format!(
        "{}.{}.",
        seg(&json!({"alg": "none", "kid": "kid-a"})),
        seg(&good)
    );
    assert_eq!(judge(&none, &[a]), token_refused(V::Malformed));
    let none = format!(
        "{}.{}.AAAA",
        seg(&json!({"alg": "none", "kid": "kid-a"})),
        seg(&good)
    );
    assert_eq!(judge(&none, &[a]), token_refused(V::BadAlg));
    let issuer = token(
        a,
        &header_typ(None),
        &with_claim("iss", json!("https://evil.example")),
    );
    assert_eq!(judge(&issuer, &[a]), token_refused(V::BadIssuer));
    let old = token(
        a,
        &header_typ(None),
        &changed(|c| {
            c.insert("iat".into(), json!(NOW - 7200));
            c.insert("exp".into(), json!(NOW - 3600));
        }),
    );
    assert_eq!(judge(&old, &[a]), token_refused(V::Expired));
    // The size bound of an access token is 4,096 bytes, checked first.
    let padded = token(
        a,
        &header_typ(None),
        &with_claim("pad", json!("p".repeat(4000))),
    );
    assert!(padded.len() > 4096);
    assert_eq!(judge(&padded, &[a]), token_refused(V::TooLong));
}

#[test]
fn a_refusal_names_the_rule_and_repeats_nothing_of_the_token() {
    let secret = "SECRET-SUBJECT-1234";
    let payload = changed(|c| {
        c.insert("sub".into(), json!(secret));
        c.insert("client_id".into(), json!("client with space"));
    });
    let e = check(&payload).unwrap_err();
    assert!(!format!("{e} {e:?}").contains("space"));
    // A good token's Debug shows the key and the times, not the subject, the client, the scope or the jti.
    let t = check_with(TierMode::Off, &with_claim("sub", json!(secret))).unwrap();
    let shown = format!("{t:?}");
    for hidden in [secret, CLIENT_ID, "openid", "j-1"] {
        assert!(!shown.contains(hidden), "{shown}");
    }
    assert!(shown.contains("kid-a"));
}

#[test]
fn every_refusal_has_a_distinct_stable_code_that_is_its_text() {
    use meldframe_oidc::ScopeError as S;
    let all = [
        E::Token(V::BadAudience),
        E::NotAnAccessToken,
        E::SubjectMissing,
        E::ClientMissing,
        E::ClientInvalid,
        E::ClientMismatch,
        E::Scope(S::Missing),
        E::Scope(S::NotText),
        E::Scope(S::TooLong),
        E::Scope(S::Empty),
        E::Scope(S::Malformed),
        E::Scope(S::TooMany),
        E::Jti(JtiError::Missing),
        E::Jti(JtiError::Invalid),
        E::TierMissing,
        E::SenderConstrained,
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
    assert_eq!(sorted.len(), all.len(), "{codes:?}");
    assert_eq!(E::Token(V::Expired).code(), "token_expired");
}
