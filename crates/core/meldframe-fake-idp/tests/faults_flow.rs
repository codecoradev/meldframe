//! The switches as the endpoints carry them out: what `/authorize` and `/token` write is what the consumer refuses.

mod common;

use common::*;
use meldframe_fake_idp::Fault;
use meldframe_oidc::{AccessError, CallbackError, Returned, VerifyError as V};

const SCOPE: [&str; 2] = ["openid", "offline_access"];

#[tokio::test]
async fn a_wrong_issuer_in_the_authorization_response_ends_the_login() {
    let idp = start().await;
    let (attempt, url) = {
        let a = attempt();
        let url = auth_url(&idp, WEB, WEB_REDIRECT, &["openid"], &a, None);
        (a, url)
    };
    idp.control().set(Fault::WrongIssuer, true);
    let back = returned(&get_url(&url).await);
    assert_ne!(back["iss"], idp.issuer());
    let refused = attempt.finish(
        Returned {
            state: &back["state"],
            iss: back.get("iss").map(String::as_str),
        },
        idp.issuer(),
        NOW,
    );
    assert_eq!(refused.unwrap_err(), CallbackError::Issuer);
}

#[tokio::test]
async fn the_token_endpoint_writes_the_switches_into_what_it_issues() {
    let idp = start().await;
    let keys = jwks(&idp).await;
    idp.control().set(Fault::BadSignature, true);
    let tokens = agent_login(&idp, &SCOPE).await;
    let refused = check_access(
        &idp,
        &keys,
        &text(&tokens, "access_token"),
        NOW,
        meldframe_oidc::TierMode::Off,
    );
    assert_eq!(refused.unwrap_err(), AccessError::Token(V::BadSignature));
}
