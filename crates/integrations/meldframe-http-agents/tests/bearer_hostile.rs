//! The hostile corpus of the bearer resolver (ADR-0022, slice 15c): every token that breaks a rule is refused as an
//! unauthenticated call with the code of the rule, and none of them makes a grant, a principal or a request of the
//! grant table that a good token would not make.

mod common;

use common::*;
use meldframe_auth::{AuthError, Authenticator, Credential};
use meldframe_fake_idp::{Fault, Key};
use meldframe_http_agents::TierMode;
use meldframe_identity::IdentityStore;

async fn refused_with(w: &World, token: &str, code: &str) {
    let (error, codes) = w.refused(token).await;
    assert!(
        matches!(error, AuthError::Unauthenticated),
        "{code}: {error:?}"
    );
    assert_eq!(codes, [code], "{code}");
    assert!(
        w.grants().is_empty(),
        "{code}: a refused token made a grant"
    );
}

#[tokio::test]
async fn a_token_for_another_resource_is_refused() {
    let w = world().await;
    for resource in [
        "http://127.0.0.1:8080/",
        "http://127.0.0.1:8080/mcp/",
        "http://127.0.0.1:8080/other",
        "https://127.0.0.1:8080/mcp",
        "http://127.0.0.1:8081/mcp",
        "https://other.example/audience",
        "",
    ] {
        let token = w.token_of(AGENT, SUB, ALL, resource);
        let (error, codes) = w.refused(&token).await;
        assert!(matches!(error, AuthError::Unauthenticated), "{resource}");
        assert_eq!(codes, ["audience_mismatch"], "{resource}");
    }
    assert!(w.grants().is_empty());
}

#[tokio::test]
async fn the_switches_of_the_provider_each_make_a_refused_token() {
    for (fault, code) in [
        (Fault::WrongIssuer, "issuer_mismatch"),
        (Fault::WrongAudience, "audience_mismatch"),
        (Fault::Expired, "token_expired"),
        (Fault::BadSignature, "signature_invalid"),
        (Fault::WrongType, "typ_not_allowed"),
    ] {
        let w = world().await;
        w.idp.control().set(fault, true);
        refused_with(&w, &w.token(), code).await;
        w.idp.control().set(fault, false);
        // The same world with the switch off lets the same call reach the grant table.
        let (error, codes) = w.refused(&w.token()).await;
        assert!(
            matches!(error, AuthError::Denied(_)),
            "{fault:?}: {error:?}"
        );
        assert_eq!(codes, ["grant_pending"], "{fault:?}");
    }
}

#[tokio::test]
async fn a_token_that_lives_too_long_is_refused() {
    let w = world_ttl(25 * HOUR).await;
    refused_with(&w, &w.token(), "lifetime_too_long").await;
    let w = world_ttl(24 * HOUR).await;
    let (error, codes) = w.refused(&w.token()).await;
    assert!(matches!(error, AuthError::Denied(_)), "{error:?}");
    assert_eq!(
        codes,
        ["grant_pending"],
        "a life of exactly 24 hours is allowed"
    );
}

#[tokio::test]
async fn a_token_signed_with_a_key_the_provider_does_not_publish_is_refused() {
    let w = world().await;
    w.idp.control().sign_with(Key::B);
    // Key B is not in the key set: the client fetches the set once and the verification does not know the key.
    refused_with(&w, &w.token(), "kid_unknown").await;
}

#[tokio::test]
async fn a_token_that_is_not_yet_valid_or_from_the_future_is_refused() {
    let w = world().await;
    let token = w.token();
    // The resolver's clock is an hour behind the provider's: the token is from the future.
    w.time.set(NOW - HOUR);
    let (error, codes) = w.refused(&token).await;
    assert!(matches!(error, AuthError::Unauthenticated));
    assert_eq!(codes.len(), 1);
    assert!(
        ["token_issued_in_future", "token_not_yet_valid"].contains(&codes[0]),
        "{codes:?}"
    );
    assert!(w.grants().is_empty());
}

#[tokio::test]
async fn an_expired_token_is_refused_from_its_exp_plus_the_leeway() {
    let w = world().await;
    let token = w.token();
    // `exp` plus the 60 seconds of leeway is the first second it is refused.
    w.time.advance(HOUR + 59);
    let (error, _) = w.refused(&token).await;
    assert!(matches!(error, AuthError::Denied(_)), "{error:?}");
    w.time.advance(1);
    let (error, codes) = w.refused(&token).await;
    assert!(matches!(error, AuthError::Unauthenticated), "{error:?}");
    assert_eq!(codes, ["token_expired"]);
}

#[tokio::test]
async fn text_that_is_not_a_token_is_refused() {
    let w = world().await;
    let long = "a".repeat(4097);
    let dotted = format!("{0}.{0}.{0}", "a".repeat(2000));
    for text in [
        "",
        " ",
        "x",
        "a.b",
        "a.b.c",
        "a.b.c.d",
        "..",
        "eyJhbGciOiJub25lIn0.e30.",
        "not a token at all",
        "\u{202e}.\u{200b}.\u{0}",
        "é.é.é",
        long.as_str(),
        dotted.as_str(),
    ] {
        let (error, codes) = w.refused(text).await;
        assert!(
            matches!(error, AuthError::Unauthenticated),
            "{text:?}: {error:?}"
        );
        assert_eq!(codes.len(), 1, "{text:?}: {codes:?}");
    }
    assert!(w.grants().is_empty());
}

#[tokio::test]
async fn a_token_over_the_cap_is_refused_before_the_provider_is_asked() {
    let w = world().await;
    w.idp.control().set(Fault::Down, true);
    // With the provider down a long token is still a refusal and not an outage: nothing was fetched for it.
    let (error, codes) = w.refused(&"a".repeat(4097)).await;
    assert!(matches!(error, AuthError::Unauthenticated));
    assert_eq!(codes, ["access_token_too_long"]);
}

#[tokio::test]
async fn a_cookie_is_no_credential_here() {
    let w = world().await;
    let error = w
        .resolver
        .authenticate(Credential::cookie("a-session-cookie"))
        .await
        .expect_err("a cookie is refused");
    assert!(matches!(error, AuthError::Unauthenticated));
    assert_eq!(w.codes(), ["credential_not_bearer"]);
}

#[tokio::test]
async fn tier_words_are_read_only_when_required() {
    // Off: the scope may be anything, including nothing.
    let w = world().await;
    let token = w.token_of(AGENT, SUB, &[], RESOURCE);
    let (error, codes) = w.refused(&token).await;
    assert!(matches!(error, AuthError::Denied(_)), "{error:?}");
    assert_eq!(codes, ["grant_pending"]);

    // Required: a token with no tier word is refused, and so is one with only a word nobody defined.
    let w = world_in(TierMode::Required).await;
    for scope in [
        &[][..],
        &["offline_access"],
        &["meldframe:admin"],
        &["meldframe:"],
    ] {
        let token = w.token_of(AGENT, SUB, scope, RESOURCE);
        let (error, codes) = w.refused(&token).await;
        assert!(
            matches!(error, AuthError::Unauthenticated),
            "{scope:?}: {error:?}"
        );
        assert_eq!(codes.len(), 1, "{scope:?}: {codes:?}");
    }
    assert!(w.grants().is_empty());
    let token = w.token_of(AGENT, SUB, &["meldframe:read"], RESOURCE);
    let (error, codes) = w.refused(&token).await;
    assert!(matches!(error, AuthError::Denied(_)), "{error:?}");
    assert_eq!(codes, ["grant_pending"]);
}

#[tokio::test]
async fn a_subject_or_a_client_the_grant_table_cannot_hold_is_refused() {
    let w = world().await;
    for sub in ["", "a\u{202e}b", "a\u{200b}b", "a\nb"] {
        let token = w.token_of(AGENT, sub, ALL, RESOURCE);
        let (error, codes) = w.refused(&token).await;
        assert!(
            matches!(error, AuthError::Unauthenticated),
            "{sub:?}: {error:?}"
        );
        assert_eq!(codes.len(), 1, "{sub:?}: {codes:?}");
    }
    for client in ["", "a\u{202e}b", "a b\u{0}"] {
        let token = w.token_of(client, SUB, ALL, RESOURCE);
        let (error, codes) = w.refused(&token).await;
        assert!(
            matches!(error, AuthError::Unauthenticated),
            "{client:?}: {error:?}"
        );
        assert_eq!(codes.len(), 1, "{client:?}: {codes:?}");
    }
    assert!(w.grants().is_empty());
}

#[tokio::test]
async fn a_subject_with_no_person_makes_no_grant_and_no_person() {
    let w = world().await;
    let token = w.token_of(AGENT, "nobody-signed-in", ALL, RESOURCE);
    let (error, codes) = w.refused(&token).await;
    assert!(matches!(error, AuthError::Denied(_)), "{error:?}");
    assert_eq!(codes, ["grant_requires_sign_in"]);
    assert!(w.grants().is_empty());
    assert!(
        w.store
            .lock()
            .unwrap()
            .person_by_subject(
                &meldframe_identity::Subject::new(w.idp.issuer(), "nobody-signed-in").unwrap()
            )
            .unwrap()
            .is_none(),
        "an agent's token never makes a person"
    );
}

#[tokio::test]
async fn no_refusal_repeats_what_the_token_said() {
    let w = world().await;
    let secret_sub = "sub-that-must-not-leak-1f3a";
    let secret_client = "client-that-must-not-leak-9b7e";
    for token in [
        w.token_of(secret_client, secret_sub, ALL, "https://other.example/x"),
        w.token_of(secret_client, "nobody-1f3a", ALL, RESOURCE),
    ] {
        let (error, codes) = w.refused(&token).await;
        let said = format!("{error} {error:?} {codes:?} {:?}", w.resolver);
        for needle in [secret_sub, secret_client, token.as_str(), "nobody-1f3a"] {
            assert!(!said.contains(needle), "{needle} leaked in {said}");
        }
    }
}
