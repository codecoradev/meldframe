//! The back-channel logout token (ADR-0022, slice 6; OpenID Connect Back-Channel Logout 1.0 section 2.4): what a
//! token must say to end a person's sessions, on top of the signature and claim rules of 5a. Every case is signed with
//! a good key and changes one thing, so the rule under test is the one that refuses it. The named negative cases of the
//! 5a review are here: an ID token and an access token are not logout tokens.

// Under WASM these tests run through wasm-bindgen-test (`just wasm-test`), from the same source as the native run.
#[cfg(target_arch = "wasm32")]
use wasm_bindgen_test::wasm_bindgen_test as test;

mod common;

use common::id::EVENT;
use common::login::CLIENT;
use common::logout::*;
use common::*;
use meldframe_oidc::{
    JtiError, LogoutError as E, LogoutRules, MAX_LOGOUT_LIFETIME_SECS, VerifyError as V,
    verify_logout_token,
};
use serde_json::{Value, json};

fn token_refused(e: V) -> Result<(), E> {
    Err(E::Token(e))
}

#[test]
fn the_good_logout_token_is_read() {
    let t = read(&logout_claims()).unwrap();
    assert_eq!((t.jti(), t.kid()), ("j-logout-1", "kid-a"));
    assert_eq!(
        (t.issued_at(), t.expires_at()),
        (LOGOUT_NOW - 10, LOGOUT_NOW + 90)
    );
    // The subject and the session id are readable on the logout the replay set makes of the token, and nowhere else.
    let a = accepted(&logout_claims());
    assert_eq!(
        (a.subject(), a.sid(), a.jti()),
        (Some("gh_subject"), Some("sid-1"), "j-logout-1")
    );
    // Either of `sub` and `sid` is enough, and the other is None.
    let only_sid = accepted(&without("sub"));
    assert_eq!((only_sid.subject(), only_sid.sid()), (None, Some("sid-1")));
    let only_sub = accepted(&without("sid"));
    assert_eq!(
        (only_sub.subject(), only_sub.sid()),
        (Some("gh_subject"), None)
    );
    assert_eq!(MAX_LOGOUT_LIFETIME_SECS, 120);
}

#[test]
fn the_header_type_is_logout_jwt_and_is_required() {
    let r = check_full(
        &logout_header(Some("logout+jwt")),
        &logout_claims(),
        LOGOUT_NOW,
    );
    assert!(r.is_ok());
    for typ in [
        None,
        Some("JWT"),
        Some("at+jwt"),
        Some("LOGOUT+JWT"),
        Some("logout+JWT"),
        Some("logout+jwt "),
        Some(" logout+jwt"),
        Some("application/logout+jwt"),
        Some("logout"),
        Some(""),
    ] {
        let r = check_full(&logout_header(typ), &logout_claims(), LOGOUT_NOW);
        assert_eq!(r.map(|_| ()), token_refused(V::BadTyp), "{typ:?}");
    }
}

#[test]
fn an_id_token_is_refused_as_a_logout_token() {
    let id = |aud: Value| {
        json!({"iss": ISS, "aud": aud, "sub": "gh_subject", "sid": "sid-1", "nonce": "n-1",
               "iat": LOGOUT_NOW - 10, "exp": LOGOUT_NOW + 90, "jti": "j-id"})
    };
    // By its `typ`, as an ID token has `JWT` or none.
    for typ in [None, Some("JWT")] {
        let r = check_full(&logout_header(typ), &id(json!(CLIENT)), LOGOUT_NOW);
        assert_eq!(r.map(|_| ()), token_refused(V::BadTyp), "{typ:?}");
    }
    // With the `typ` forged: no `events`, so no logout token, whatever else it says; and with the member as well, the
    // nonce says what it is.
    let h = logout_header(Some("logout+jwt"));
    assert_eq!(
        check_full(&h, &id(json!(CLIENT)), LOGOUT_NOW).map(|_| ()),
        Err(E::EventsMissing)
    );
    let mut both = id(json!(CLIENT));
    both["events"] = json!({EVENT: {}});
    assert_eq!(
        check_full(&h, &both, LOGOUT_NOW).map(|_| ()),
        Err(E::NoncePresent)
    );
}

#[test]
fn an_access_token_is_refused_as_a_logout_token() {
    let access = json!({"iss": ISS, "aud": CLIENT, "sub": "gh_subject", "client_id": "c", "scope": "openid",
        "jti": "j-a", "iat": LOGOUT_NOW - 10, "exp": LOGOUT_NOW + 90});
    for typ in [None, Some("at+jwt"), Some("JWT")] {
        let r = check_full(&logout_header(typ), &access, LOGOUT_NOW);
        assert_eq!(r.map(|_| ()), token_refused(V::BadTyp), "{typ:?}");
    }
    let h = logout_header(Some("logout+jwt"));
    assert_eq!(
        check_full(&h, &access, LOGOUT_NOW).map(|_| ()),
        Err(E::EventsMissing)
    );
    // An access token for the resource has the wrong audience for the web client.
    let for_resource = json!({"iss": ISS, "aud": AUD, "sub": "s", "jti": "j", "iat": LOGOUT_NOW - 10, "exp": LOGOUT_NOW + 90});
    assert_eq!(
        check_full(&h, &for_resource, LOGOUT_NOW).map(|_| ()),
        token_refused(V::BadAudience)
    );
}

#[test]
fn events_is_the_one_member_of_the_back_channel_event_with_an_empty_object() {
    assert_eq!(check(&with_events(json!({EVENT: {}}))), Ok(()));
    assert_eq!(check(&without("events")), Err(E::EventsMissing));
    let slash = format!("{EVENT}/");
    let https = EVENT.replace("http://", "https://");
    let upper = EVENT.to_uppercase();
    let spaced = format!("{EVENT} ");
    let front = EVENT.replace("backchannel", "frontchannel");
    for bad in [
        json!(null),
        json!([]),
        json!([EVENT]),
        json!({}),
        json!("x"),
        json!(EVENT),
        json!(0),
        json!(true),
        // The member's value must be the empty object.
        json!({EVENT: null}),
        json!({EVENT: []}),
        json!({EVENT: [{}]}),
        json!({EVENT: true}),
        json!({EVENT: "x"}),
        json!({EVENT: 0}),
        json!({EVENT: {"a": 1}}),
        json!({EVENT: {"a": {}}}),
        // The member's name must be the one the specification gives, to the byte.
        json!({slash: {}}),
        json!({https: {}}),
        json!({upper: {}}),
        json!({spaced: {}}),
        json!({front: {}}),
        json!({"backchannel-logout": {}}),
        json!({"": {}}),
        // And it must be the only member: another event type beside it is refused too.
        json!({EVENT: {}, "http://schemas.openid.net/event/frontchannel-logout": {}}),
        json!({EVENT: {}, "x": {}}),
    ] {
        assert_eq!(
            check(&with_events(bad.clone())),
            Err(E::EventsInvalid),
            "{bad}"
        );
    }
}

#[test]
fn a_member_named_twice_is_not_read() {
    let a = key_a();
    let h = logout_header(Some("logout+jwt")).to_string();
    let head = format!(
        r#""iss":"{ISS}","aud":"{CLIENT}","sub":"s","sid":"x","jti":"j","iat":{},"exp":{}"#,
        LOGOUT_NOW - 10,
        LOGOUT_NOW + 90
    );
    for events in [
        format!(r#""events":{{"{EVENT}":{{}},"{EVENT}":{{}}}}"#),
        format!(r#""events":{{"{EVENT}":{{}}}},"events":{{"{EVENT}":{{}}}}"#),
        format!(r#""events":{{"{EVENT}":{{"a":1,"a":2}}}}"#),
    ] {
        let text = format!("{{{head},{events}}}");
        let t = token_raw(a, h.as_bytes(), text.as_bytes());
        let rules = LogoutRules::new(ISS, CLIENT, LOGOUT_NOW).unwrap();
        let r = verify_logout_token(&t, &jwks_of(&[a]), &rules).map(|_| ());
        assert_eq!(r, token_refused(V::Malformed), "{events}");
    }
}

#[test]
fn a_nonce_is_refused_whatever_it_holds() {
    for nonce in [
        json!("n-1"),
        json!(""),
        json!(null),
        json!(0),
        json!([]),
        json!({}),
    ] {
        let r = check(&with_claim("nonce", nonce.clone()));
        assert_eq!(r, Err(E::NoncePresent), "{nonce}");
    }
}

#[test]
fn at_least_one_of_sub_and_sid_and_each_one_there_is_good() {
    assert_eq!(check(&without("sub")), Ok(()));
    assert_eq!(check(&without("sid")), Ok(()));
    let neither = changed(|c| {
        c.remove("sub");
        c.remove("sid");
    });
    assert_eq!(check(&neither), Err(E::NoSubjectOrSid));
    // A claim that is there and is not good is refused, even when the other one is fine.
    assert_eq!(check(&with_claim("sub", json!(""))), Err(E::SubjectInvalid));
    assert_eq!(check(&with_claim("sid", json!(""))), Err(E::SidInvalid));
    for sid in [
        json!(null),
        json!(7),
        json!(["s"]),
        json!({"s": 1}),
        json!(true),
        json!("s".repeat(256)),
    ] {
        assert_eq!(
            check(&with_claim("sid", sid.clone())),
            Err(E::SidInvalid),
            "{sid}"
        );
        // And as the only claim.
        let only = changed(|c| {
            c.remove("sub");
            c.insert("sid".into(), sid.clone());
        });
        assert_eq!(check(&only), Err(E::SidInvalid), "alone {sid}");
    }
    assert_eq!(check(&with_claim("sid", json!("s".repeat(255)))), Ok(()));
    for sub in [json!(null), json!(7), json!(["s"]), json!("s".repeat(256))] {
        assert_eq!(
            check(&with_claim("sub", sub.clone())),
            token_refused(V::BadSubject),
            "{sub}"
        );
    }
    // An empty one does not count as being there: with only an empty `sub`, there is nothing to end a session by.
    let empty_only = changed(|c| {
        c.remove("sid");
        c.insert("sub".into(), json!(""));
    });
    assert_eq!(check(&empty_only), Err(E::SubjectInvalid));
}

#[test]
fn the_audience_is_the_web_client_alone() {
    assert_eq!(check(&with_claim("aud", json!(CLIENT))), Ok(()));
    assert_eq!(check(&with_claim("aud", json!([CLIENT]))), Ok(()));
    for aud in [
        json!([CLIENT, "other"]),
        json!(["other", CLIENT]),
        json!([CLIENT, CLIENT]),
    ] {
        assert_eq!(
            check(&with_claim("aud", aud.clone())),
            Err(E::AudienceNotSole),
            "{aud}"
        );
    }
    let upper = CLIENT.to_uppercase();
    let spaced = format!("{CLIENT} ");
    for aud in [
        json!("other"),
        json!(upper),
        json!(spaced),
        json!(""),
        json!(null),
        json!(7),
        json!([]),
        json!(["other"]),
        json!([CLIENT, 7]),
        json!(AUD),
    ] {
        assert_eq!(
            check(&with_claim("aud", aud.clone())),
            token_refused(V::BadAudience),
            "{aud}"
        );
    }
    assert_eq!(check(&without("aud")), token_refused(V::BadAudience));
}

#[test]
fn azp_when_there_is_the_web_client() {
    assert_eq!(check(&with_claim("azp", json!(CLIENT))), Ok(()));
    for azp in [
        json!("other"),
        json!(""),
        json!(null),
        json!(7),
        json!([CLIENT]),
        json!(CLIENT.to_uppercase()),
    ] {
        assert_eq!(
            check(&with_claim("azp", azp.clone())),
            Err(E::AzpMismatch),
            "{azp}"
        );
    }
}

#[test]
fn the_issuer_is_the_configured_one() {
    for iss in [
        json!("https://evil.example"),
        json!(format!("{ISS}/")),
        json!(null),
        json!(7),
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
fn the_life_is_at_most_120_seconds() {
    let life = |secs: u64| {
        changed(|c| {
            c.insert("iat".into(), json!(LOGOUT_NOW - 10));
            c.insert("exp".into(), json!(LOGOUT_NOW - 10 + secs));
        })
    };
    assert_eq!(check(&life(MAX_LOGOUT_LIFETIME_SECS)), Ok(()));
    assert_eq!(check(&life(1)), Ok(()));
    assert_eq!(
        check(&life(MAX_LOGOUT_LIFETIME_SECS + 1)),
        token_refused(V::LifetimeTooLong)
    );
    // A token of an hour or a day, as an ID token or an access token has, is not a logout token.
    assert_eq!(check(&life(3600)), token_refused(V::LifetimeTooLong));
    assert_eq!(check(&life(86_400)), token_refused(V::LifetimeTooLong));
    assert_eq!(check(&life(0)), token_refused(V::BadExp));
    // A missing `exp` or `iat` is refused (the specification requires both).
    assert_eq!(check(&without("exp")), token_refused(V::BadExp));
    assert_eq!(check(&without("iat")), token_refused(V::BadIat));
}

#[test]
fn the_times_are_judged_at_the_callers_clock_with_the_leeway() {
    let p = logout_claims();
    // exp is LOGOUT_NOW + 90: good until 60 seconds past it, refused from then on.
    assert!(check_at(&p, LOGOUT_NOW + 90 + 59).is_ok());
    assert_eq!(
        check_at(&p, LOGOUT_NOW + 90 + 60).map(|_| ()),
        token_refused(V::Expired)
    );
    assert_eq!(
        check_at(&p, LOGOUT_NOW + 100_000).map(|_| ()),
        token_refused(V::Expired)
    );
    // iat is LOGOUT_NOW - 10: a clock that is 70 seconds behind sees it 60 ahead (good) and 71 behind refuses it.
    assert!(check_at(&p, LOGOUT_NOW - 10 - 60).is_ok());
    assert_eq!(
        check_at(&p, LOGOUT_NOW - 10 - 61).map(|_| ()),
        token_refused(V::IssuedInFuture)
    );
}

#[test]
fn the_jti_is_a_good_id() {
    assert_eq!(check(&without("jti")), Err(E::Jti(JtiError::Missing)));
    let long = "j".repeat(256);
    for bad in [
        json!(""),
        json!(null),
        json!(7),
        json!(long),
        json!("a b"),
        json!("a\r\nb"),
        json!("j\u{202e}"),
        json!("j\u{0}"),
        json!("caf\u{e9}"),
    ] {
        assert_eq!(
            check(&with_claim("jti", bad.clone())),
            Err(E::Jti(JtiError::Invalid)),
            "{bad}"
        );
    }
    assert_eq!(check(&with_claim("jti", json!("j".repeat(255)))), Ok(()));
}

#[test]
fn what_5a_refuses_is_refused_here_with_its_own_word() {
    let a = key_a();
    let b = key_b();
    let rules = LogoutRules::new(ISS, CLIENT, LOGOUT_NOW).unwrap();
    let judge = |t: &str, keys: &[&common::TestKey]| {
        verify_logout_token(t, &jwks_of(keys), &rules).map(|_| ())
    };
    let h = logout_header(Some("logout+jwt"));
    let good = logout_claims();
    let by_b = token(
        b,
        &json!({"alg": "RS256", "typ": "logout+jwt", "kid": "kid-a"}),
        &good,
    );
    assert_eq!(judge(&by_b, &[a]), token_refused(V::BadSignature));
    let unknown = token(
        b,
        &json!({"alg": "RS256", "typ": "logout+jwt", "kid": "kid-b"}),
        &good,
    );
    assert_eq!(judge(&unknown, &[a]), token_refused(V::UnknownKid));
    let none = format!(
        "{}.{}.AAAA",
        seg(&json!({"alg": "none", "typ": "logout+jwt", "kid": "kid-a"})),
        seg(&good)
    );
    assert_eq!(judge(&none, &[a]), token_refused(V::BadAlg));
    let hs = json!({"alg": "HS256", "typ": "logout+jwt", "kid": "kid-a"});
    let hs = format!("{}.{}.AAAA", seg(&hs), seg(&good));
    assert_eq!(judge(&hs, &[a]), token_refused(V::BadAlg));
    // The size bound is the 8 KiB of an ID token or a logout token, and a token of 5,000 bytes is under it.
    let five = token(a, &h, &with_claim("pad", json!("p".repeat(4000))));
    assert!(five.len() > 4096 && five.len() < 8192);
    assert_eq!(judge(&five, &[a]), Ok(()));
    let big = token(a, &h, &with_claim("pad", json!("p".repeat(8200))));
    assert_eq!(judge(&big, &[a]), token_refused(V::TooLong));
}

#[test]
fn an_empty_issuer_or_client_is_no_configuration() {
    assert_eq!(
        LogoutRules::new("", CLIENT, LOGOUT_NOW).unwrap_err().code(),
        "expected_issuer_empty"
    );
    assert_eq!(
        LogoutRules::new(ISS, "", LOGOUT_NOW).unwrap_err().code(),
        "expected_audience_empty"
    );
}

#[test]
fn a_refusal_names_the_rule_and_repeats_nothing_of_the_token() {
    let secret = "SECRET-SID-9876";
    let t = read(&with_claim("sid", json!(secret))).unwrap();
    let shown = format!("{t:?}");
    for hidden in [secret, "gh_subject", "j-logout-1"] {
        assert!(!shown.contains(hidden), "{shown}");
    }
    assert!(shown.contains("kid-a"));
    let too_long = format!("{secret}{}", "s".repeat(256));
    let e = check(&with_claim("sid", json!(too_long))).unwrap_err();
    assert_eq!(e, E::SidInvalid);
    assert!(!format!("{e} {e:?}").contains("SECRET"));
}

#[test]
fn every_refusal_has_a_distinct_stable_code_that_is_its_text() {
    let all = [
        E::Token(V::BadTyp),
        E::EventsMissing,
        E::EventsInvalid,
        E::NoncePresent,
        E::AudienceNotSole,
        E::AzpMismatch,
        E::SubjectInvalid,
        E::SidInvalid,
        E::NoSubjectOrSid,
        E::Jti(JtiError::Missing),
        E::Jti(JtiError::Invalid),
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
}
