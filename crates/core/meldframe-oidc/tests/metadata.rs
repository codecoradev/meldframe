//! The protected resource metadata document of RFC 9728 and the addresses it is served at (ADR-0022, slice 6): golden
//! documents, byte for byte, and every address held to the plain shape.

// Under WASM these tests run through wasm-bindgen-test (`just wasm-test`), from the same source as the native run.
#[cfg(target_arch = "wasm32")]
use wasm_bindgen_test::wasm_bindgen_test as test;

use meldframe_oidc::{
    METADATA_ROOT_PATH, MetadataError as E, Resource, TierMode, metadata_document,
};
use serde_json::{Value, json};

const ISSUER: &str = "https://gatehouse.example";

fn resource() -> Resource {
    Resource::new("https://meldframe.example/mcp").unwrap()
}

/// A golden file is the document and nothing else; an editor's final newline is not part of it.
fn golden(file: &str) -> &str {
    file.trim_end_matches('\n')
}

#[test]
fn the_document_with_tier_scopes_off_is_the_golden_one() {
    let doc = metadata_document(&resource(), ISSUER, TierMode::Off).unwrap();
    assert_eq!(
        doc,
        golden(include_str!("golden/resource-metadata-off.json"))
    );
}

#[test]
fn the_document_with_tier_scopes_required_lists_the_three_words() {
    let doc = metadata_document(&resource(), ISSUER, TierMode::Required).unwrap();
    assert_eq!(
        doc,
        golden(include_str!("golden/resource-metadata-required.json"))
    );
}

#[test]
fn a_loopback_resource_and_an_issuer_with_a_path_have_a_golden_document() {
    let loopback = Resource::new("http://127.0.0.1:8080/mcp").unwrap();
    let doc = metadata_document(&loopback, "http://localhost:9000/tenant/a", TierMode::Off);
    assert_eq!(
        doc.unwrap(),
        golden(include_str!("golden/resource-metadata-loopback.json"))
    );
}

#[test]
fn the_document_is_canonical_json_with_the_four_members_of_the_decision() {
    for mode in [TierMode::Off, TierMode::Required] {
        let doc = metadata_document(&resource(), ISSUER, mode).unwrap();
        // Compact (no whitespace outside strings), the members in sorted order, and the same text every time.
        assert!(!doc.contains(' ') && !doc.contains('\n'));
        let keys: Vec<&str> = [
            "authorization_servers",
            "bearer_methods_supported",
            "resource",
            "scopes_supported",
        ]
        .to_vec();
        let positions: Vec<usize> = keys
            .iter()
            .map(|k| doc.find(&format!("\"{k}\"")).unwrap())
            .collect();
        assert!(positions.windows(2).all(|w| w[0] < w[1]), "{doc}");
        assert_eq!(doc, metadata_document(&resource(), ISSUER, mode).unwrap());
        let value: Value = serde_json::from_str(&doc).unwrap();
        let members = value.as_object().unwrap();
        assert_eq!(members.len(), 4);
        assert_eq!(value["resource"], json!("https://meldframe.example/mcp"));
        assert_eq!(value["authorization_servers"], json!([ISSUER]));
        assert_eq!(value["bearer_methods_supported"], json!(["header"]));
    }
    // `offline_access` is always listed (without it a client gets a one-hour token and no refresh); the tier words
    // only when they are required, and then in the order Read, Change, Delete.
    let scopes = |mode| {
        let doc = metadata_document(&resource(), ISSUER, mode).unwrap();
        serde_json::from_str::<Value>(&doc).unwrap()["scopes_supported"].clone()
    };
    assert_eq!(scopes(TierMode::Off), json!(["offline_access"]));
    assert_eq!(
        scopes(TierMode::Required),
        json!([
            "offline_access",
            "meldframe:read",
            "meldframe:change",
            "meldframe:delete"
        ])
    );
}

#[test]
fn an_authorization_server_that_is_not_a_plain_address_is_refused() {
    let long = format!("https://gatehouse.example/{}", "a".repeat(2048));
    for bad in [
        "",
        "gatehouse.example",
        "http://gatehouse.example",
        "https://gatehouse",
        "https://127.0.0.1",
        "https://GATEHOUSE.example",
        "https://user:pw@gatehouse.example",
        "https://gatehouse.example?x=1",
        "https://gatehouse.example#x",
        "https://gatehouse.example/%2e%2e",
        "https://gatehouse.example/../x",
        "https://gatehouse.example\"",
        "https://gatehouse.example\\x",
        "https://gatehouse.example\r\nX: y",
        "https://gatehouse.example/\u{202e}",
        "https://gatehouse.ex\u{e4}mple",
        " https://gatehouse.example",
        "https://gatehouse.example ",
        &long,
    ] {
        let r = metadata_document(&resource(), bad, TierMode::Off);
        assert_eq!(r, Err(E::BadAuthorizationServer), "{bad:?}");
    }
    // A trailing slash is part of an issuer that has one, and is not for this crate to remove.
    let slash = metadata_document(&resource(), "https://gatehouse.example/", TierMode::Off);
    assert!(slash.unwrap().contains("\"https://gatehouse.example/\""));
}

#[test]
fn the_metadata_address_is_the_well_known_path_put_before_the_path_of_the_resource() {
    assert_eq!(METADATA_ROOT_PATH, "/.well-known/oauth-protected-resource");
    for (resource, url, path) in [
        (
            "https://meldframe.example/mcp",
            "https://meldframe.example/.well-known/oauth-protected-resource/mcp",
            "/.well-known/oauth-protected-resource/mcp",
        ),
        (
            "https://meldframe.example",
            "https://meldframe.example/.well-known/oauth-protected-resource",
            "/.well-known/oauth-protected-resource",
        ),
        (
            "https://app.meldframe.example:8443/a/b/mcp",
            "https://app.meldframe.example:8443/.well-known/oauth-protected-resource/a/b/mcp",
            "/.well-known/oauth-protected-resource/a/b/mcp",
        ),
        (
            "http://localhost:8080/mcp",
            "http://localhost:8080/.well-known/oauth-protected-resource/mcp",
            "/.well-known/oauth-protected-resource/mcp",
        ),
    ] {
        let r = Resource::new(resource).unwrap();
        assert_eq!(
            (r.metadata_url(), r.metadata_path()),
            (url.to_owned(), path.to_owned())
        );
    }
}

#[test]
fn a_metadata_address_is_itself_a_plain_address_and_a_different_resource() {
    // The document's own address is not a resource of the same server by accident: a trailing slash cannot be there.
    let r = resource();
    assert!(Resource::new(&r.metadata_url()).is_ok());
    assert_ne!(r.metadata_url(), r.as_str());
}

#[test]
fn a_refusal_has_a_stable_code_that_is_its_text() {
    let e = E::BadAuthorizationServer;
    assert_eq!(
        (e.code(), e.to_string()),
        ("authorization_server_invalid", e.code().to_owned())
    );
}
