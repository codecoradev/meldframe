//! The code flow with PKCE as Meldframe runs it, for a person and for an agent, and the refresh grant. Every token is
//! judged by the rules of `meldframe-oidc`.

mod common;

use common::*;
use meldframe_fake_idp::{Client, Clock, FakeIdp, Settings};
use meldframe_oidc::TierMode;

#[tokio::test]
async fn a_web_login_gives_an_id_token_the_rules_of_the_attempt_accept() {
    let idp = start().await;
    let keys = jwks(&idp).await;
    let login = web_login(&idp).await;
    assert_eq!(login.back["iss"], idp.issuer());
    let id = check_id(
        &idp,
        &keys,
        &text(&login.tokens, "id_token"),
        &login.redeemed,
        NOW,
    )
    .expect("a good ID token");
    assert_eq!(id.subject(), "gh_person_1");
    assert!(id.sid().is_some_and(|sid| sid.starts_with("sid-")));
    assert_eq!(id.claims().str("name"), Some("Test Person"));
    // No resource was asked for, so the access token is opaque: there is nothing for the verifier to read.
    let access = text(&login.tokens, "access_token");
    assert!(access.starts_with("opaque-"));
    let refused = check_access(&idp, &keys, &access, NOW, TierMode::Off).unwrap_err();
    assert_eq!(
        refused,
        meldframe_oidc::AccessError::Token(meldframe_oidc::VerifyError::Malformed)
    );
    // The web client asked for no `offline_access`: no refresh token.
    assert!(login.tokens.get("refresh_token").is_none());
}

#[tokio::test]
async fn an_agent_login_for_a_resource_gives_a_jwt_the_agent_rules_accept() {
    let idp = start().await;
    let keys = jwks(&idp).await;
    let tokens = agent_login(&idp, &["openid", "offline_access"]).await;
    let token = check_access(
        &idp,
        &keys,
        &text(&tokens, "access_token"),
        NOW,
        TierMode::Required,
    );
    // Required means the token must carry `meldframe:read`: the fake serves no such word, so none is asked for.
    assert_eq!(token.unwrap_err(), meldframe_oidc::AccessError::TierMissing);
    let token = check_access(
        &idp,
        &keys,
        &text(&tokens, "access_token"),
        NOW,
        TierMode::Off,
    )
    .expect("a good access token");
    assert_eq!((token.subject(), token.client_id()), ("gh_person_1", AGENT));
    assert_eq!(token.kid(), "fake-key-a");
    assert_eq!(token.expires_at() - token.issued_at(), 3600);
    assert!(tokens["refresh_token"].is_string() && tokens.get("id_token").is_some());
}

#[tokio::test]
async fn a_request_without_openid_is_served_and_gets_no_id_token() {
    // The ADR could not confirm that Gatehouse issues a resource-bound token without `openid profile`: the fake does.
    let idp = start().await;
    let keys = jwks(&idp).await;
    let tokens = agent_login(&idp, &["offline_access"]).await;
    assert!(tokens.get("id_token").is_none() && tokens["refresh_token"].is_string());
    let token = check_access(
        &idp,
        &keys,
        &text(&tokens, "access_token"),
        NOW,
        TierMode::Off,
    );
    assert_eq!(token.expect("a good access token").subject(), "gh_person_1");
}

#[tokio::test]
async fn the_tier_words_travel_in_the_token_when_the_provider_serves_them() {
    let mut settings = Settings::new(vec![Client::public(AGENT).redirect(AGENT_REDIRECT)]);
    settings.clock = Clock::fixed(NOW);
    settings.serve_tier_words = true;
    let idp = FakeIdp::start(settings).await.unwrap();
    let keys = jwks(&idp).await;
    let tokens = agent_login(
        &idp,
        &[
            "openid",
            "offline_access",
            "meldframe:read",
            "meldframe:change",
        ],
    )
    .await;
    let token = check_access(
        &idp,
        &keys,
        &text(&tokens, "access_token"),
        NOW,
        TierMode::Required,
    )
    .expect("a token with the read word");
    let tiers = token.claimed_tiers();
    assert!(tiers.read() && !tiers.delete());
}

#[tokio::test]
async fn a_refresh_token_is_used_once_and_gives_a_later_token() {
    let idp = start().await;
    let keys = jwks(&idp).await;
    let tokens = agent_login(&idp, &["openid", "offline_access"]).await;
    let first = check_access(
        &idp,
        &keys,
        &text(&tokens, "access_token"),
        NOW,
        TierMode::Off,
    )
    .unwrap();
    idp.control().clock().set(NOW + 600);
    let refresh = text(&tokens, "refresh_token");
    let form = [
        ("grant_type", "refresh_token"),
        ("refresh_token", refresh.as_str()),
        ("client_id", AGENT),
    ];
    let reply = post_token(&idp, None, &form).await;
    assert_eq!(reply.status, 200, "{}", reply.text());
    let next = check_access(
        &idp,
        &keys,
        &text(&reply.json(), "access_token"),
        NOW + 600,
        TierMode::Off,
    )
    .unwrap();
    // A refresh mints a later `iat` with no new consent: why the ADR cannot tell a refresh from a consent by `iat`.
    assert_eq!(next.issued_at(), first.issued_at() + 600);
    assert_ne!(text(&reply.json(), "refresh_token"), refresh);
    let again = post_token(&idp, None, &form).await;
    assert_eq!(
        (again.status, again.json()["error"].as_str()),
        (400, Some("invalid_grant"))
    );
}

#[tokio::test]
async fn a_refresh_may_narrow_the_scope_and_never_widen_it_or_be_used_by_another_client() {
    let idp = start().await;
    let tokens = agent_login(&idp, &["openid", "offline_access"]).await;
    let mut refresh = text(&tokens, "refresh_token");
    // Narrower: fine, and the new token says so.
    let reply = post_token(
        &idp,
        None,
        &[
            ("grant_type", "refresh_token"),
            ("refresh_token", &refresh),
            ("scope", "openid"),
            ("client_id", AGENT),
        ],
    )
    .await;
    assert_eq!(
        (reply.status, reply.json()["scope"].as_str()),
        (200, Some("openid"))
    );
    assert!(
        reply.json().get("refresh_token").is_none(),
        "no offline_access left, no refresh token"
    );
    // Wider: refused, and the token is spent.
    refresh = text(
        &agent_login(&idp, &["openid", "offline_access"]).await,
        "refresh_token",
    );
    let reply = post_token(
        &idp,
        None,
        &[
            ("grant_type", "refresh_token"),
            ("refresh_token", &refresh),
            ("scope", "openid profile"),
            ("client_id", AGENT),
        ],
    )
    .await;
    assert_eq!(reply.json()["error"], "invalid_scope");
    // Another client's token is refused.
    refresh = text(
        &agent_login(&idp, &["openid", "offline_access"]).await,
        "refresh_token",
    );
    let reply = post_token(
        &idp,
        Some((WEB, SECRET)),
        &[("grant_type", "refresh_token"), ("refresh_token", &refresh)],
    )
    .await;
    assert_eq!(reply.json()["error"], "invalid_grant");
}
