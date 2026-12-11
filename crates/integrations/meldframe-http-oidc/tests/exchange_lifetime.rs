//! The life of the ID token: the cap is one hour unless the operator names what the provider issues. Gatehouse's ID
//! tokens live 10 hours by default (`OAUTH_ID_TOKEN_TTL_S` 36000), so a sign-in against it needs
//! `MELDFRAME_OIDC_ID_TOKEN_TTL_S=36000` (`docs/operations.md`, "Connecting to Gatehouse"); without it the exchange is a
//! `LifetimeTooLong` and the person is sent back with `?login_error=token`. The default stays a hardening cap.

mod common;

use common::*;
use meldframe_http_oidc::OidcError;
use meldframe_oidc::{IdTokenError, VerifyError};

/// The fake with ID tokens that live 10 hours, as Gatehouse's do by default.
async fn ten_hour_provider(time: &Time) -> meldframe_fake_idp::FakeIdp {
    let settings = fake_settings(time, |mut s| {
        s.token_ttl = 36_000;
        s
    });
    meldframe_fake_idp::FakeIdp::start(settings)
        .await
        .expect("the fake starts on loopback")
}

#[tokio::test]
async fn a_ten_hour_id_token_is_refused_under_the_default_cap() {
    let time = Time::at(NOW);
    let idp = ten_hour_provider(&time).await;
    let client = client(idp.issuer(), &time);
    let error = err(login(&client, &idp, &time).await);
    assert_eq!(
        error,
        OidcError::Token(IdTokenError::Token(VerifyError::LifetimeTooLong))
    );
    assert_eq!(error.login_error(), "token");
}

#[tokio::test]
async fn naming_the_providers_ten_hours_lets_the_sign_in_through_and_no_more() {
    let time = Time::at(NOW);
    let idp = ten_hour_provider(&time).await;
    let ok = settings_for(idp.issuer())
        .id_token_lifetime_secs(36_000)
        .unwrap();
    let client = client_with(ok, &time);
    assert!(login(&client, &idp, &time).await.is_ok());

    // The cap is the figure named, not a switch: a token one second longer is still refused.
    let short = settings_for(idp.issuer())
        .id_token_lifetime_secs(35_999)
        .unwrap();
    let client = client_with(short, &time);
    let error = err(login(&client, &idp, &time).await);
    assert_eq!(
        error,
        OidcError::Token(IdTokenError::Token(VerifyError::LifetimeTooLong))
    );
}
