//! The real discovery document of Gatehouse's labs instance (fetched once on 10 Dec 2026), read by the client.

mod common;

use common::*;
use meldframe_http_oidc::{ClientAuth, OidcError};

/// The discovery document of Gatehouse's labs instance, fetched once on 10 Dec 2026 (public metadata, no secret in it).
const GATEHOUSE_LABS: &str = include_str!("fixtures/gatehouse-labs-discovery.json");
const GATEHOUSE_LABS_ISSUER: &str = "https://gatehouse-labs.azfirazka.com/api/auth";

#[tokio::test]
async fn the_real_gatehouse_document_is_read_with_its_issuer_path_and_its_methods() {
    // The document names its own address everywhere, so the stub's address takes its place in the text; every other
    // member is the real one.
    let stub = discovery_stub(|doc, issuer| {
        let text = GATEHOUSE_LABS.replace(GATEHOUSE_LABS_ISSUER, issuer);
        *doc = serde_json::from_str(&text).unwrap();
    })
    .await;
    let time = Time::at(NOW);
    let found = client(&stub.issuer, &time)
        .discovery()
        .await
        .expect("a document");
    let at = |path: &str| format!("{}{path}", stub.issuer);
    assert_eq!(found.authorization_endpoint(), at("/oauth2/authorize"));
    assert_eq!(found.token_endpoint(), at("/oauth2/token"));
    assert_eq!(found.jwks_uri(), at("/jwks"));
    assert_eq!(
        found.end_session_endpoint(),
        Some(at("/oauth2/end-session").as_str())
    );
    // `client_secret_basic` is among the three methods it lists, and the response carries `iss`.
    assert_eq!(found.client_auth(), ClientAuth::Basic);
    assert!(found.iss_in_response());
}

#[tokio::test]
async fn the_real_gatehouse_document_for_another_issuer_is_refused() {
    // The same real document served under an address that is not the issuer it names is a document for another issuer.
    let stub = discovery_stub(|doc, _| {
        *doc = serde_json::from_str(GATEHOUSE_LABS).unwrap();
    })
    .await;
    let time = Time::at(NOW);
    let error = client(&stub.issuer, &time).discovery().await.unwrap_err();
    assert!(matches!(error, OidcError::Document(_)), "{error:?}");
}
