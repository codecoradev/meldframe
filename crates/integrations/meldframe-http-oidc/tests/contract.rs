//! The client against a provider that is not the fake: with `MELDFRAME_IDP_CONTRACT_URL=<issuer>` the same reads run
//! against that issuer (the discovery document and the key set, which need no client and no person). Without it the test
//! prints `SKIPPED`; `MELDFRAME_REQUIRE_IDP_CONTRACT=1` makes that a failure. The same function runs against the fake
//! every time, so it is itself tested.
//!
//! This build speaks plain http on loopback only, so an `https` issuer is refused with its message and is not read: a
//! real provider is reached after slice 10 (TLS), and until then only through something on loopback in front of it.

mod common;

use common::*;
use meldframe_http_oidc::{OidcClient, Settings, SettingsError};
use meldframe_oidc::Lookup;

const VARIABLE: &str = "MELDFRAME_IDP_CONTRACT_URL";
const REQUIRE: &str = "MELDFRAME_REQUIRE_IDP_CONTRACT";

/// What any provider this client can use must give: a document that passes the client's rules, endpoints of one origin,
/// a key set with a key that can verify, and both held after the first read.
async fn read(issuer: &str, time: &Time) {
    let settings = Settings::new(
        issuer,
        "contract-client",
        "contract-secret-not-a-real-one",
        REDIRECT,
    )
    .expect("settings");
    let client = OidcClient::new(settings, time.clock()).expect("a client");
    let document = client
        .discovery()
        .await
        .unwrap_or_else(|e| panic!("discovery: {e}"));
    assert!(
        document.authorization_endpoint().starts_with("http"),
        "{}",
        document.authorization_endpoint()
    );
    assert!(document.token_endpoint().starts_with("http"));
    assert!(document.jwks_uri().starts_with("http"));
    let keys = client
        .keys(None)
        .await
        .unwrap_or_else(|e| panic!("key set: {e}"));
    assert!(keys.usable() >= 1, "no key that can verify a token");
    assert!(keys.len() <= 16);
    // Both are held: a second read is no call.
    let calls = client.requests_made();
    client.discovery().await.unwrap();
    client.keys(None).await.unwrap();
    assert_eq!(
        calls, 2,
        "one request each for the document and the key set"
    );
    assert_eq!(client.requests_made(), calls);
    // A key that nobody published is not a key.
    assert!(!matches!(
        keys.get("no-such-key-published-by-anyone"),
        Lookup::Found(_)
    ));
}

#[tokio::test]
async fn the_reads_the_client_needs_work_against_the_fake() {
    let time = Time::at(NOW);
    let idp = start(&time).await;
    read(idp.issuer(), &time).await;
}

#[tokio::test]
async fn the_reads_the_client_needs_work_against_the_provider_named_by_the_variable() {
    let Ok(issuer) = std::env::var(VARIABLE) else {
        if std::env::var(REQUIRE).is_ok_and(|v| v == "1") {
            panic!("{VARIABLE} is not set and {REQUIRE}=1");
        }
        println!(
            "SKIPPED: set {VARIABLE} to the issuer of a provider on loopback to run this against it"
        );
        return;
    };
    if issuer.starts_with("https://") {
        // The one honest answer for now: refused, with the words that say why.
        let error = Settings::new(
            &issuer,
            "contract-client",
            "contract-secret-not-a-real-one",
            REDIRECT,
        )
        .unwrap_err();
        assert_eq!(error, SettingsError::Https);
        assert!(error.to_string().contains("TLS"));
        println!(
            "SKIPPED: {VARIABLE} is an https issuer, which this build refuses (no TLS stack until slice 10)"
        );
        if std::env::var(REQUIRE).is_ok_and(|v| v == "1") {
            panic!("{REQUIRE}=1 and the issuer is https");
        }
        return;
    }
    let time = Time::at(
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_secs(),
    );
    read(&issuer, &time).await;
}
