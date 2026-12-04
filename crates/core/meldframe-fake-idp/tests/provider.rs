//! The fake as a provider that can be looked at: where it listens, its discovery document and its key set.

mod common;

use common::*;
use meldframe_fake_idp::{ClientError, Fault, Key, request};
use meldframe_oidc::TierMode;
use std::time::Duration;

#[tokio::test]
async fn it_listens_on_loopback_and_calls_out_nowhere_else() {
    let idp = start().await;
    assert!(idp.addr().ip().is_loopback());
    assert!(idp.issuer().starts_with("http://127.0.0.1:") && !idp.issuer().ends_with('/'));
    // The client the fake and its tests use takes no other target: no TLS, no name, no other address, no port left out.
    let wait = Duration::from_secs(1);
    for url in [
        "https://127.0.0.1:1/",
        "http://example.com:80/",
        "http://127.0.0.1.evil.example:80/",
        "http://127.0.0.1/",
        "http://10.0.0.1:80/",
        "http://127.0.0.2:80/",
        "http://user@127.0.0.1:80/",
        "http://127.0.0.1:0/",
        "ftp://127.0.0.1:21/",
    ] {
        assert_eq!(
            request("GET", url, &[], b"", wait).await.unwrap_err(),
            ClientError::NotLoopback,
            "{url}"
        );
    }
}

#[tokio::test]
async fn discovery_names_the_issuer_and_its_endpoints() {
    let idp = start().await;
    let reply = get(&idp, "/.well-known/openid-configuration").await;
    assert_eq!(reply.status, 200);
    assert_eq!(reply.header("cache-control"), Some("no-store"));
    let doc = reply.json();
    assert_eq!(doc["issuer"], idp.issuer());
    for (name, path) in [
        ("authorization_endpoint", "/authorize"),
        ("token_endpoint", "/token"),
        ("jwks_uri", "/jwks.json"),
        ("end_session_endpoint", "/end-session"),
    ] {
        assert_eq!(doc[name], idp.url(path), "{name}");
    }
    assert_eq!(
        doc["code_challenge_methods_supported"],
        serde_json::json!(["S256"])
    );
    assert_eq!(
        doc["id_token_signing_alg_values_supported"],
        serde_json::json!(["RS256"])
    );
    assert_eq!(doc["authorization_response_iss_parameter_supported"], true);
    assert_eq!(doc["backchannel_logout_supported"], true);
    assert_eq!(doc["backchannel_logout_session_supported"], true);
    assert!(
        !doc["scopes_supported"].to_string().contains("meldframe:"),
        "tier words are off until they are served"
    );
}

#[tokio::test]
async fn the_key_set_is_one_rsa_key_that_meldframe_oidc_takes() {
    let idp = start().await;
    let reply = get(&idp, "/jwks.json").await;
    assert_eq!(reply.header("cache-control"), Some("public, max-age=3600"));
    let keys = jwks(&idp).await;
    assert_eq!((keys.len(), keys.usable()), (1, 1));
}

#[tokio::test]
async fn reset_puts_every_switch_and_key_back() {
    let idp = start().await;
    let control = idp.control();
    for fault in [
        Fault::Expired,
        Fault::BadSignature,
        Fault::WrongIssuer,
        Fault::WrongType,
        Fault::WrongAudience,
        Fault::Empty500,
    ] {
        control.set(fault, true);
    }
    control.skew(5000);
    control.slow(Duration::from_secs(30));
    control.publish(&[Key::B]);
    control.sign_with(Key::B);
    control.reset();
    let keys = jwks(&idp).await;
    let token = control.access_token(AGENT, "gh_person_1", &["openid"], RESOURCE);
    let checked = check_access(&idp, &keys, &token, NOW, TierMode::Off).expect("a good token");
    assert_eq!(checked.kid(), "fake-key-a");
}
