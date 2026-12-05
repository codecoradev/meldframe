//! The three readers the client of the provider shares with this crate (ADR-0022, slice 11a): the plain address, the
//! plain client id and the strict JSON object. The cases that matter for each (the shapes of an address, the member
//! that repeats) are tested where they were written (`authorize.rs`, `jwks.rs`, `claims.rs`); these pin that the
//! public names are the same readers and not a second copy.

// Under WASM these tests run through wasm-bindgen-test (`just wasm-test`), from the same source as the native run.
#[cfg(target_arch = "wasm32")]
use wasm_bindgen_test::wasm_bindgen_test as test;

use meldframe_oidc::{plain_address, plain_client_id, strict_object};

#[test]
fn the_public_address_rule_is_the_one_the_authorization_url_uses() {
    for good in [
        "https://gatehouse.example",
        "https://gatehouse.example/tenant/one",
        "http://127.0.0.1:8080",
        "http://localhost:9",
        "http://[::1]:7",
    ] {
        assert!(plain_address(good), "{good}");
    }
    for bad in [
        "",
        "http://gatehouse.example",
        "https://127.0.0.1",
        "https://idp",
        "https://u:p@gatehouse.example",
        "https://gatehouse.example?x=1",
        "https://gatehouse.example/#f",
        "https://gatehouse.example/a%2fb",
        "ftp://gatehouse.example",
    ] {
        assert!(!plain_address(bad), "{bad}");
    }
}

#[test]
fn the_public_client_id_rule_is_visible_ascii_of_one_to_2048_bytes() {
    assert!(plain_client_id("mf_web_client"));
    assert!(plain_client_id("https://client.example/metadata.json"));
    assert!(plain_client_id(&"a".repeat(2048)));
    assert!(!plain_client_id(""));
    assert!(!plain_client_id(&"a".repeat(2049)));
    assert!(!plain_client_id("has space"));
    assert!(!plain_client_id("tab\there"));
    assert!(!plain_client_id("caf\u{e9}"));
}

#[test]
fn the_public_strict_reader_takes_one_object_and_refuses_a_repeated_member() {
    let object = strict_object(br#"{"a":1,"b":{"c":[1,2]}}"#).expect("an object");
    assert_eq!(object.len(), 2);
    assert!(strict_object(br#"{"a":1,"a":2}"#).is_none());
    assert!(strict_object(br#"{"a":{"b":1,"b":2}}"#).is_none());
    assert!(strict_object(b"[]").is_none());
    assert!(strict_object(br#"{"a":1} {"b":2}"#).is_none());
    assert!(strict_object(b"\xff").is_none());
    assert!(strict_object(b"").is_none());
}
