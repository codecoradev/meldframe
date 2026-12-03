//! The hostile corpus, first half (ADR-0022, slice 5a): the shape of a token, its header, its key and its signature.
//! Every case is signed with a good key where it can be, so that the one rule under test is the one that refuses it.

// Under WASM these tests run through wasm-bindgen-test (`just wasm-test`), from the same source as the native run.
#[cfg(target_arch = "wasm32")]
use wasm_bindgen_test::wasm_bindgen_test as test;

mod common;

use common::*;
use meldframe_oidc::{Accept, MAX_ACCESS_TOKEN, MAX_ID_TOKEN, VerifyError as E, verify_signature};
use serde_json::{Value, json};

fn header_with(key: &TestKey, change: impl FnOnce(&mut serde_json::Map<String, Value>)) -> Value {
    let mut header = header_of(key);
    change(header.as_object_mut().unwrap());
    header
}

#[test]
fn the_good_token_of_each_size_is_taken() {
    for key in [key_a(), key_b(), key_c()] {
        let signed = verify(&good(key), &jwks_of(&[key])).expect("a good token");
        assert_eq!(signed.kid(), key.kid);
        assert_eq!(signed.payload(), claims().to_string().as_bytes());
    }
}

#[test]
fn the_key_comes_from_the_kid_among_several() {
    let (a, b) = (key_a(), key_b());
    let jwks = jwks_of(&[a, b]);
    assert_eq!(verify(&good(b), &jwks).unwrap().kid(), "kid-b");
    assert_eq!(verify(&good(a), &jwks).unwrap().kid(), "kid-a");
}

#[test]
fn the_algorithm_is_rs256_and_nothing_else() {
    let a = key_a();
    let bad = [
        "none", "None", "NONE", "", "HS256", "HS384", "RS384", "RS512", "PS256", "ES256", "EdDSA",
        "rs256", "RS256 ",
    ];
    for alg in bad.map(|alg| json!(alg)).into_iter().chain([
        json!(null),
        json!(256),
        json!(["RS256"]),
        json!({"alg": "RS256"}),
        json!(true),
    ]) {
        let header = header_with(a, |h| _ = h.insert("alg".into(), alg.clone()));
        assert_eq!(refused(a, &header, &claims()), E::BadAlg, "alg {alg}");
    }
    let header = header_with(a, |h| _ = h.remove("alg"));
    assert_eq!(refused(a, &header, &claims()), E::BadAlg);
}

#[test]
fn an_unsigned_token_is_refused_whatever_its_third_segment_holds() {
    let a = key_a();
    let jwks = jwks_of(&[a]);
    let head = seg(&json!({"alg": "none", "kid": "kid-a"}));
    let body = seg(&claims());
    for tail in ["", "x", &b64(b"anything")] {
        assert!(verify(&format!("{head}.{body}.{tail}"), &jwks).is_err());
    }
}

#[test]
fn hs256_signed_with_the_public_key_as_the_secret_is_refused() {
    // The classic confusion: the verifier is handed the public key and a token that claims HS256 with it as the secret.
    let a = key_a();
    let jwks = jwks_of(&[a]);
    let head = seg(&json!({"alg": "HS256", "typ": "JWT", "kid": "kid-a"}));
    let body = seg(&claims());
    let secret = a.jwk()["n"].as_str().unwrap().as_bytes().to_vec();
    let mac = hmac_sha256(&secret, format!("{head}.{body}").as_bytes());
    assert_eq!(
        verify(&format!("{head}.{body}.{}", b64(&mac)), &jwks).unwrap_err(),
        E::BadAlg
    );
}

fn hmac_sha256(key: &[u8], message: &[u8]) -> Vec<u8> {
    use rsa::sha2::{Digest, Sha256};
    let key = if key.len() > 64 {
        Sha256::digest(key).to_vec()
    } else {
        key.to_vec()
    };
    let pad = |byte: u8| {
        (0..64)
            .map(|i| key.get(i).unwrap_or(&0) ^ byte)
            .collect::<Vec<u8>>()
    };
    let inner = Sha256::new()
        .chain_update(pad(0x36))
        .chain_update(message)
        .finalize();
    Sha256::new()
        .chain_update(pad(0x5c))
        .chain_update(inner)
        .finalize()
        .to_vec()
}

#[test]
fn a_header_that_names_its_own_key_is_refused() {
    // Each of these would let the sender pick the key. The `jwk` case is signed by the attacker's own key, which is a
    // valid RS256 signature for the key the header carries: only the rule against the member refuses it.
    let (a, b) = (key_a(), key_b());
    let attacker = b.jwk();
    for (name, value) in [
        ("jku", json!("https://evil.example/jwks.json")),
        ("jwk", attacker),
        ("x5u", json!("https://evil.example/cert.pem")),
        ("x5c", json!(["MIIB"])),
        ("crit", json!(["exp"])),
        ("crit", json!([])),
        ("jku", json!(null)),
        ("x5c", json!("")),
    ] {
        let header = header_with(a, |h| _ = h.insert(name.into(), value.clone()));
        assert_eq!(
            refused(a, &header, &claims()),
            E::ForbiddenHeader,
            "{name}: {value}"
        );
    }
    let header = header_with(b, |h| _ = h.insert("jwk".into(), b.jwk()));
    let jwks = jwks_of(&[a]);
    assert!(verify(&token(b, &header, &claims()), &jwks).is_err());
}

#[test]
fn the_kid_is_present_and_found_in_the_key_set() {
    let a = key_a();
    for kid in [
        json!(null),
        json!(7),
        json!(""),
        json!(["kid-a"]),
        json!("k".repeat(257)),
    ] {
        let header = header_with(a, |h| _ = h.insert("kid".into(), kid.clone()));
        assert_eq!(refused(a, &header, &claims()), E::BadKid, "kid {kid}");
    }
    let header = header_with(a, |h| _ = h.remove("kid"));
    assert_eq!(refused(a, &header, &claims()), E::BadKid);
    let header = header_with(a, |h| _ = h.insert("kid".into(), json!("kid-z")));
    assert_eq!(refused(a, &header, &claims()), E::UnknownKid);
    let header = header_with(a, |h| _ = h.insert("kid".into(), json!("KID-A")));
    assert_eq!(
        refused(a, &header, &claims()),
        E::UnknownKid,
        "a kid is compared exactly"
    );
}

#[test]
fn typ_is_absent_or_at_jwt_or_jwt() {
    let a = key_a();
    for ok in [json!("at+jwt"), json!("JWT")] {
        let header = header_with(a, |h| _ = h.insert("typ".into(), ok.clone()));
        assert!(
            verify(&token(a, &header, &claims()), &jwks_of(&[a])).is_ok(),
            "typ {ok}"
        );
    }
    let header = header_with(a, |h| _ = h.remove("typ"));
    assert!(verify(&token(a, &header, &claims()), &jwks_of(&[a])).is_ok());
    for bad in [
        json!("logout+jwt"),
        json!("jwt"),
        json!("AT+JWT"),
        json!("secevent+jwt"),
        json!(""),
        json!(1),
        json!(null),
    ] {
        let header = header_with(a, |h| _ = h.insert("typ".into(), bad.clone()));
        assert_eq!(refused(a, &header, &claims()), E::BadTyp, "typ {bad}");
    }
}

#[test]
fn a_caller_that_expects_another_typ_gets_it() {
    let a = key_a();
    let header = header_with(a, |h| _ = h.insert("typ".into(), json!("logout+jwt")));
    let token = token(a, &header, &claims());
    let jwks = jwks_of(&[a]);
    assert_eq!(
        verify_signature(&token, &jwks, &Accept::access_token()).unwrap_err(),
        E::BadTyp
    );
    assert!(verify_signature(&token, &jwks, &Accept::access_token().typ(&["logout+jwt"])).is_ok());
}

#[test]
fn the_header_is_one_json_object_with_no_repeated_member() {
    let a = key_a();
    let jwks = jwks_of(&[a]);
    let payload = claims().to_string();
    let raw = |header: &[u8]| verify(&token_raw(a, header, payload.as_bytes()), &jwks).unwrap_err();
    // Two `alg` members: a parser that keeps the last would read "none", one that keeps the first would read RS256.
    assert_eq!(
        raw(br#"{"alg":"RS256","alg":"none","kid":"kid-a"}"#),
        E::Malformed
    );
    assert_eq!(
        raw(br#"{"alg":"none","alg":"RS256","kid":"kid-a"}"#),
        E::Malformed
    );
    assert_eq!(
        raw(br#"{"alg":"RS256","kid":"kid-b","kid":"kid-a"}"#),
        E::Malformed
    );
    for bytes in [
        &br#"["RS256"]"#[..],
        br#""RS256""#,
        b"null",
        b"",
        b"{",
        b"{\"alg\":\"RS256\"} x",
        b"\xff\xfe",
        b"{\"alg\":\"RS\xff\"}",
    ] {
        assert_eq!(raw(bytes), E::Malformed, "{bytes:?}");
    }
    let deep = format!("{}{}", "[".repeat(1000), "]".repeat(1000));
    assert_eq!(
        raw(format!(r#"{{"alg":"RS256","kid":"kid-a","x":{deep}}}"#).as_bytes()),
        E::Malformed
    );
}

#[test]
fn a_key_that_is_not_allowed_is_refused_not_unknown() {
    // A 1,024-bit key in the set: a token that names it must not be answered as an unknown kid, which would send the
    // caller to fetch the set again for nothing.
    let a = key_a();
    let small =
        json!({"kty": "RSA", "kid": "kid-small", "n": b64(&odd_modulus(1024)), "e": "AQAB"});
    let jwks = meldframe_oidc::Jwks::parse(&jwks_json(&[a.jwk(), small])).unwrap();
    let header = json!({"alg": "RS256", "kid": "kid-small"});
    assert_eq!(
        verify(&token(a, &header, &claims()), &jwks).unwrap_err(),
        E::KeyRefused
    );
}

#[test]
fn the_shape_of_the_token_is_three_plain_segments() {
    let a = key_a();
    let jwks = jwks_of(&[a]);
    let good = good(a);
    let parts: Vec<&str> = good.split('.').collect();
    let (h, p, s) = (parts[0], parts[1], parts[2]);
    for (what, token) in [
        ("empty", String::new()),
        ("one segment", h.to_string()),
        ("two segments", format!("{h}.{p}")),
        ("four segments", format!("{h}.{p}.{s}.{s}")),
        ("five segments (a JWE)", format!("{h}.{p}.{s}.{s}.{s}")),
        ("empty header", format!(".{p}.{s}")),
        ("empty payload", format!("{h}..{s}")),
        ("empty signature", format!("{h}.{p}.")),
        ("padding", format!("{h}=.{p}.{s}")),
        ("a space", format!("{h} .{p}.{s}")),
        ("a newline", format!("{h}.{p}.{s}\n")),
        (
            "the standard alphabet",
            format!("{}+/.{p}.{s}", &h[..h.len() - 2]),
        ),
        ("a non-ASCII letter", format!("{h}.{p}.é{s}")),
        ("a bearer prefix", format!("Bearer {good}")),
        ("a trailing dot", format!("{good}.")),
    ] {
        assert_eq!(verify(&token, &jwks).unwrap_err(), E::Malformed, "{what}");
    }
}

/// The same segment with the lowest bit of its last character flipped: when the segment ends in leftover bits, this is
/// a second spelling of the same bytes.
fn respelled(segment: &str) -> String {
    const ALPHABET: &str = "ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789-_";
    let (rest, last) = segment.split_at(segment.len() - 1);
    let value = ALPHABET.find(last).unwrap();
    format!("{rest}{}", &ALPHABET[value ^ 1..=value ^ 1])
}

#[test]
fn trailing_bits_of_a_segment_are_not_silently_dropped() {
    // The last base64 character of a segment may carry bits that decode to nothing. A second spelling of the same
    // bytes is not what was signed. Each case is signed over its own spelling (the signature segment cannot be), so a
    // decoder that ignores the leftover bits would take the token: only the canonical check refuses it.
    let a = key_a();
    let jwks = jwks_of(&[a]);
    let (head, mut body) = (seg(&header_of(a)), seg(&claims()));
    let mut payload = claims();
    while body.len() % 4 == 0 {
        payload["pad"] = json!(payload["pad"].as_str().unwrap_or("").to_string() + "p");
        body = seg(&payload);
    }
    assert!(head.len() % 4 != 0, "the header segment has leftover bits");
    let sign = |head: &str, body: &str| {
        format!("{head}.{body}.{}", b64(&a.sign(&format!("{head}.{body}"))))
    };
    assert!(verify(&sign(&head, &body), &jwks).is_ok());
    for (what, token) in [
        ("header", sign(&respelled(&head), &body)),
        ("payload", sign(&head, &respelled(&body))),
        ("signature", {
            let good = sign(&head, &body);
            let (input, sig) = good.rsplit_once('.').unwrap();
            format!("{input}.{}", respelled(sig))
        }),
    ] {
        assert_eq!(verify(&token, &jwks).unwrap_err(), E::Malformed, "{what}");
    }
}

#[test]
fn the_size_of_a_token_is_bounded_before_any_work() {
    let a = key_a();
    let jwks = jwks_of(&[a]);
    assert_eq!(
        verify(&"a".repeat(5 * 1024 * 1024), &jwks).unwrap_err(),
        E::TooLong
    );
    assert_eq!(
        verify(&"a".repeat(MAX_ACCESS_TOKEN + 1), &jwks).unwrap_err(),
        E::TooLong
    );
    // A scope of 10,000 entries does not fit, so it is refused for its size and nothing reads it.
    let mut payload = claims();
    payload["scope"] = json!(vec!["read"; 10_000].join(" "));
    assert_eq!(
        verify(&token(a, &header_of(a), &payload), &jwks).unwrap_err(),
        E::TooLong
    );
    // The ID token and logout token bound is larger, and a caller cannot raise the bound beyond it.
    let ok = good_of_len(a, MAX_ID_TOKEN);
    assert!(ok.len() <= MAX_ID_TOKEN && ok.len() > MAX_ACCESS_TOKEN);
    assert_eq!(verify(&ok, &jwks).unwrap_err(), E::TooLong);
    for bound in [MAX_ID_TOKEN, usize::MAX] {
        let accept = Accept::access_token().max_len(bound);
        assert!(
            verify_signature(&ok, &jwks, &accept).is_ok(),
            "bound {bound}"
        );
    }
    let over = good_of_len(a, MAX_ID_TOKEN + 100);
    let accept = Accept::access_token().max_len(usize::MAX);
    assert_eq!(
        verify_signature(&over, &jwks, &accept).unwrap_err(),
        E::TooLong
    );
}

/// A good token whose length is `limit` or up to 4 bytes under it, made by padding one claim.
fn good_of_len(key: &TestKey, limit: usize) -> String {
    let mut payload = claims();
    let mut pad = limit.saturating_sub(700) as i64;
    for _ in 0..20 {
        payload["pad"] = json!("p".repeat(pad as usize));
        let t = token(key, &header_of(key), &payload);
        let diff = limit as i64 - t.len() as i64;
        if (0..=4).contains(&diff) {
            return t;
        }
        pad += (diff * 3).div_euclid(4); // three raw bytes make four characters
    }
    panic!("no token of the length");
}

#[test]
fn a_signature_that_is_not_the_key_holders_is_refused() {
    let (a, b) = (key_a(), key_b());
    let jwks = jwks_of(&[a]);
    let good = good(a);
    let (input, sig) = good.rsplit_once('.').unwrap();
    let sig_bytes = {
        use base64::Engine as _;
        base64::engine::general_purpose::URL_SAFE_NO_PAD
            .decode(sig)
            .unwrap()
    };
    let with = |s: &[u8]| format!("{input}.{}", b64(s));
    let mut flipped = sig_bytes.clone();
    flipped[10] ^= 1;
    let mut longer = sig_bytes.clone();
    longer.push(0);
    for (what, token) in [
        ("a flipped bit", with(&flipped)),
        ("truncated", with(&sig_bytes[1..])),
        ("one byte too long", with(&longer)),
        ("zero", with(&vec![0; sig_bytes.len()])),
        (
            "all ones (above the modulus)",
            with(&vec![0xff; sig_bytes.len()]),
        ),
        ("the signature of another key under this kid", {
            let input = format!("{}.{}", seg(&header_of(a)), seg(&claims()));
            format!("{input}.{}", b64(&b.sign(&input)))
        }),
        ("the signature of the header alone", {
            let head = seg(&header_of(a));
            format!("{input}.{}", b64(&a.sign(&head)))
        }),
        ("RS384 under an RS256 header", {
            let input = format!("{}.{}", seg(&header_of(a)), seg(&claims()));
            format!("{input}.{}", b64(&a.sign_sha384(&input)))
        }),
    ] {
        assert_eq!(
            verify(&token, &jwks).unwrap_err(),
            E::BadSignature,
            "{what}"
        );
    }
    // A payload changed after signing.
    let mut altered = claims();
    altered["sub"] = json!("someone_else");
    let forged = format!(
        "{}.{}.{sig}",
        input.split('.').next().unwrap(),
        b64(altered.to_string().as_bytes())
    );
    assert_eq!(verify(&forged, &jwks).unwrap_err(), E::BadSignature);
}

#[test]
fn a_signed_token_does_not_print_its_claims() {
    let a = key_a();
    let mut payload = claims();
    payload["sub"] = json!("a-subject-that-must-not-leak");
    let signed = verify(&token(a, &header_of(a), &payload), &jwks_of(&[a])).unwrap();
    let shown = format!("{signed:?}");
    assert!(
        shown.contains("kid-a")
            && !shown.contains("must-not-leak")
            && !shown.contains("gh_subject"),
        "{shown}"
    );
}

#[test]
fn nothing_in_a_refusal_repeats_the_token() {
    let a = key_a();
    let secret = "a-secret-value-that-must-not-leak";
    for header in [
        json!({"alg": "RS256", "kid": "kid-a", "typ": secret}),
        json!({"alg": secret, "kid": "kid-a"}),
        json!({"alg": "RS256", "kid": secret}),
    ] {
        let err = refused(a, &header, &claims());
        for text in [format!("{err}"), format!("{err:?}"), err.code().to_string()] {
            assert!(!text.contains(secret) && !text.is_empty());
        }
    }
}
