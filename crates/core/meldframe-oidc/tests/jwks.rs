//! The key set (ADR-0022, slice 5a): what a JWKS document may hold, and the keys it may not be allowed to use. A key
//! the rules refuse stays in the set as refused, so a token that names it is not answered as an unknown kid.

// Under WASM these tests run through wasm-bindgen-test (`just wasm-test`), from the same source as the native run.
#[cfg(target_arch = "wasm32")]
use wasm_bindgen_test::wasm_bindgen_test as test;

mod common;

use common::*;
use meldframe_oidc::{Jwks, JwksError as E, Lookup, MAX_JWKS_BYTES, MAX_KEYS};
use serde_json::{Value, json};

fn rsa_jwk(n: &[u8], e: &[u8]) -> Value {
    json!({"kty": "RSA", "kid": "k", "n": b64(n), "e": b64(e)})
}

fn lookup(jwks: &Jwks, kid: &str) -> &'static str {
    match jwks.get(kid) {
        Lookup::Found(_) => "found",
        Lookup::Refused => "refused",
        Lookup::Unknown => "unknown",
    }
}

/// Whether a set of this one key (named `k`) keeps it as usable.
fn usable(key: Value) -> bool {
    let jwks = Jwks::parse(&jwks_json(&[key])).unwrap();
    assert_eq!(jwks.len(), 1, "a key with a kid is kept, usable or not");
    jwks.usable() == 1
}

/// The key of fixture A as the member `kid` `k`, with `change` applied to its members.
fn a_key(change: impl FnOnce(&mut serde_json::Map<String, Value>)) -> Value {
    let mut key = key_a().jwk();
    key["kid"] = json!("k");
    change(key.as_object_mut().unwrap());
    key
}

fn keys_named(kids: &[String]) -> Vec<u8> {
    jwks_json(
        &kids
            .iter()
            .map(|k| a_key(|m| _ = m.insert("kid".into(), json!(k))))
            .collect::<Vec<_>>(),
    )
}

#[test]
fn a_provider_key_set_is_read() {
    let jwks = jwks_of(&[key_a(), key_b(), key_c()]);
    assert_eq!((jwks.len(), jwks.usable()), (3, 3));
    for kid in ["kid-a", "kid-b", "kid-c"] {
        assert_eq!(lookup(&jwks, kid), "found");
    }
    assert_eq!(lookup(&jwks, "kid-d"), "unknown");
    let shown = format!("{:?}", jwks.get("kid-c"));
    assert!(
        shown.contains("4096"),
        "the debug text names the size, not the key"
    );
}

#[test]
fn the_modulus_is_2048_to_4096_bits_exactly() {
    let e = [1, 0, 1];
    for (bits, want) in [
        (8, false),
        (1024, false),
        (2047, false),
        (2048, true),
        (3072, true),
        (4096, true),
        (4097, false),
        (8192, false),
    ] {
        assert_eq!(usable(rsa_jwk(&odd_modulus(bits), &e)), want, "{bits} bits");
    }
    // The size is the number of bits of the number, not the length of the text: leading zeros do not count.
    let padded = [vec![0], odd_modulus(2048)].concat();
    let mut even = odd_modulus(2048);
    *even.last_mut().unwrap() &= !1;
    for (what, n) in [
        ("a leading zero byte", padded),
        ("no bytes", vec![]),
        ("an even modulus", even),
    ] {
        assert!(!usable(rsa_jwk(&n, &e)), "{what}");
    }
}

#[test]
fn the_public_exponent_is_odd_and_at_least_65537() {
    // `rsa` independently refuses an even e, an even n and an e of 2^33 or more; these rules are pinned here as ours.
    // [1, 0, 1, 0, 1] is 2^32 + 65537, which a reader that kept the low four bytes would take for 65537.
    let n = odd_modulus(2048);
    let cases: [(&[u8], bool); 14] = [
        (&[1, 0, 1], true),
        (&[1, 0, 3], true),
        (&[0xff; 4], true),
        (&[3], false),
        (&[1], false),
        (&[], false),
        (&[0], false),
        (&[1, 0, 0], false),
        (&[1, 0, 2], false),
        (&[0, 1, 0, 1], false),
        (&[1, 0, 0, 0, 0], false),
        (&[1, 0, 1, 0, 1], false),
        (&[0xff; 5], false),
        (&[0xff; 40], false),
    ];
    for (e, want) in cases {
        assert_eq!(usable(rsa_jwk(&n, e)), want, "e = {e:?}");
    }
}

#[test]
fn the_text_of_n_and_e_is_canonical_base64url() {
    let ok = b64(&odd_modulus(2048));
    for key in [
        json!({"kty": "RSA", "kid": "k", "n": format!("{ok}=="), "e": "AQAB"}),
        json!({"kty": "RSA", "kid": "k", "n": format!("{ok}+/"), "e": "AQAB"}),
        json!({"kty": "RSA", "kid": "k", "n": format!("{ok} "), "e": "AQAB"}),
        json!({"kty": "RSA", "kid": "k", "n": 5, "e": "AQAB"}),
        json!({"kty": "RSA", "kid": "k", "n": ok}),
        json!({"kty": "RSA", "kid": "k", "e": "AQAB"}),
    ] {
        assert!(!usable(key.clone()), "{key}");
    }
    assert!(usable(
        json!({"kty": "RSA", "kid": "k", "n": ok, "e": "AQAB"})
    ));
}

#[test]
fn use_alg_and_key_ops_must_allow_verifying_with_rs256() {
    for (name, value) in [
        ("use", json!("sig")),
        ("alg", json!("RS256")),
        ("key_ops", json!(["verify"])),
        ("key_ops", json!(["sign", "verify"])),
    ] {
        assert!(
            usable(a_key(|m| _ = m.insert(name.into(), value.clone()))),
            "{name} {value}"
        );
    }
    let refused = [
        ("use", json!("enc")),
        ("use", json!("")),
        ("use", json!(1)),
        ("alg", json!("RS384")),
        ("alg", json!("RS512")),
        ("alg", json!("PS256")),
        ("alg", json!("none")),
        ("alg", json!(null)),
        ("key_ops", json!(["sign"])),
        ("key_ops", json!("verify")),
        ("key_ops", json!([])),
    ];
    for (name, bad) in refused {
        assert!(
            !usable(a_key(|m| _ = m.insert(name.into(), bad.clone()))),
            "{name} {bad}"
        );
    }
    assert!(
        usable(a_key(|m| m.retain(|name, _| name != "use" && name != "alg"))),
        "use and alg are optional"
    );
}

#[test]
fn a_key_of_another_type_or_with_private_parts_is_refused() {
    assert!(!usable(
        json!({"kty": "EC", "kid": "k", "crv": "P-256", "x": "AA", "y": "AA"})
    ));
    assert!(!usable(json!({"kty": "oct", "kid": "k", "k": "c2VjcmV0"})));
    assert!(!usable(a_key(|m| _ = m.remove("kty"))), "no kty");
    assert!(
        !usable(a_key(|m| _ = m.insert("kty".into(), json!("rsa")))),
        "kty is compared exactly"
    );
    for private in ["d", "p", "q", "dp", "dq", "qi", "oth"] {
        assert!(
            !usable(a_key(|m| _ = m.insert(private.into(), json!("AQAB")))),
            "a public set that holds {private}"
        );
    }
}

#[test]
fn unknown_members_of_a_key_are_ignored() {
    let key = a_key(|m| {
        for (name, value) in [
            ("x5t", json!("abc")),
            ("x5c", json!(["MIIB"])),
            ("x5u", json!("https://evil.example/cert")),
            ("extra", json!({"a": [1, 2]})),
        ] {
            m.insert(name.into(), value);
        }
    });
    assert!(usable(key));
}

#[test]
fn the_kid_of_a_key_is_what_a_token_must_name() {
    let set = |kids: &[&str]| {
        Jwks::parse(&keys_named(
            &kids.iter().map(|k| k.to_string()).collect::<Vec<_>>(),
        ))
    };
    assert_eq!(
        set(&["k1", "k1"]).unwrap_err(),
        E::DuplicateKid,
        "two keys, one name: neither may be picked"
    );
    assert_eq!(
        set(&["k1", "K1"]).unwrap().len(),
        2,
        "kids are compared exactly"
    );
    assert_eq!(set(&[&"k".repeat(257)]).unwrap().len(), 0);
    let nameless = a_key(|m| _ = m.remove("kid"));
    let jwks = Jwks::parse(&jwks_json(&[
        nameless,
        json!({"kty": "RSA", "kid": 5}),
        json!({"kty": "RSA", "kid": ""}),
    ]))
    .unwrap();
    assert_eq!(
        (jwks.len(), jwks.usable()),
        (0, 0),
        "a key that no token can name is not kept"
    );
    assert_eq!(lookup(&jwks, ""), "unknown");
}

#[test]
fn the_document_is_bounded_and_strict() {
    let names = |n: usize| (0..n).map(|i| format!("k{i}")).collect::<Vec<_>>();
    assert_eq!(
        Jwks::parse(&keys_named(&names(MAX_KEYS))).unwrap().len(),
        MAX_KEYS
    );
    assert_eq!(
        Jwks::parse(&keys_named(&names(MAX_KEYS + 1))).unwrap_err(),
        E::TooManyKeys
    );
    assert_eq!(
        Jwks::parse(&vec![b' '; MAX_JWKS_BYTES + 1]).unwrap_err(),
        E::TooLarge
    );
    assert_eq!(Jwks::parse(&jwks_json(&[])).unwrap().len(), 0);
    let deep = format!(
        r#"{{"keys":[],"x":{}{}}}"#,
        "[".repeat(5000),
        "]".repeat(5000)
    );
    let cases: [(&str, &[u8]); 12] = [
        ("empty", b""),
        ("not JSON", b"keys"),
        ("an array", b"[]"),
        ("no keys member", b"{}"),
        ("keys is an object", br#"{"keys":{}}"#),
        ("keys is null", br#"{"keys":null}"#),
        ("a key that is not an object", br#"{"keys":[1]}"#),
        ("two keys members", br#"{"keys":[],"keys":[]}"#),
        (
            "a repeated member inside a key",
            br#"{"keys":[{"kty":"RSA","kty":"RSA"}]}"#,
        ),
        ("not UTF-8", b"{\"keys\":[],\"x\":\"\xff\"}"),
        ("trailing text", br#"{"keys":[]} {}"#),
        ("deep nesting", deep.as_bytes()),
    ];
    for (what, bytes) in cases {
        assert_eq!(Jwks::parse(bytes).unwrap_err(), E::Malformed, "{what}");
    }
}
