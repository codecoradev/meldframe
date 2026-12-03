//! Each switch on the logout token, judged by the rules a relying party applies (`meldframe-oidc`): the token the
//! fake sends is refused for the rule the switch is meant to break, and good with the switch off.

mod common;

use common::receiver::receiver;
use common::*;
use meldframe_fake_idp::Fault;
use meldframe_oidc::{
    LogoutError, LogoutRules, ReplayError, ReplaySet, VerifyError, verify_logout_token,
};

async fn refused_with(fault: Fault, expected: VerifyError) {
    let rp = receiver().await;
    let idp = start_with(Some(&rp.url)).await;
    let keys = jwks(&idp).await;
    let control = idp.control();
    let rules = LogoutRules::new(idp.issuer(), WEB, NOW).unwrap();
    let judge = |token: &str| verify_logout_token(token, &keys, &rules).map(|_| ());
    control
        .deliver_logout(WEB, Some("gh_person_1"), Some("sid-1"))
        .await
        .unwrap();
    assert_eq!(judge(&rp.tokens()[0]), Ok(()), "good with no switch");
    control.set(fault, true);
    control
        .deliver_logout(WEB, Some("gh_person_1"), Some("sid-1"))
        .await
        .unwrap();
    assert_eq!(
        judge(&rp.tokens()[1]),
        Err(LogoutError::Token(expected)),
        "{fault:?}"
    );
    control.set(fault, false);
    control
        .deliver_logout(WEB, Some("gh_person_1"), Some("sid-1"))
        .await
        .unwrap();
    assert_eq!(judge(&rp.tokens()[2]), Ok(()), "good again with it off");
}

#[tokio::test]
async fn a_wrong_issuer_is_refused() {
    refused_with(Fault::WrongIssuer, VerifyError::BadIssuer).await;
}

#[tokio::test]
async fn a_wrong_audience_is_refused() {
    refused_with(Fault::WrongAudience, VerifyError::BadAudience).await;
}

#[tokio::test]
async fn an_expired_token_is_refused() {
    refused_with(Fault::Expired, VerifyError::Expired).await;
}

#[tokio::test]
async fn a_bad_signature_is_refused() {
    refused_with(Fault::BadSignature, VerifyError::BadSignature).await;
}

#[tokio::test]
async fn a_token_with_the_header_of_another_kind_is_refused() {
    refused_with(Fault::WrongType, VerifyError::BadTyp).await;
}

#[tokio::test]
async fn a_token_from_the_future_is_refused() {
    let rp = receiver().await;
    let idp = start_with(Some(&rp.url)).await;
    let keys = jwks(&idp).await;
    idp.control().skew(600);
    idp.control()
        .deliver_logout(WEB, None, Some("sid-1"))
        .await
        .unwrap();
    let rules = LogoutRules::new(idp.issuer(), WEB, NOW).unwrap();
    let refused = verify_logout_token(&rp.tokens()[0], &keys, &rules).map(|_| ());
    assert_eq!(
        refused,
        Err(LogoutError::Token(VerifyError::IssuedInFuture))
    );
}

#[tokio::test]
async fn a_replayed_jti_passes_every_check_but_the_replay_set() {
    let rp = receiver().await;
    let idp = start_with(Some(&rp.url)).await;
    let keys = jwks(&idp).await;
    let control = idp.control();
    let rules = LogoutRules::new(idp.issuer(), WEB, NOW).unwrap();
    let mut replay = ReplaySet::new();
    // With the switch off every delivery has a jti of its own, so the set takes each.
    for _ in 0..2 {
        control
            .deliver_logout(WEB, None, Some("sid-1"))
            .await
            .unwrap();
    }
    let sent = rp.tokens();
    for token in &sent {
        let verified = verify_logout_token(token, &keys, &rules).unwrap();
        replay
            .accept(verified, NOW)
            .expect("a different jti each time");
    }
    control.set(Fault::ReplayedJti, true);
    for _ in 0..2 {
        control
            .deliver_logout(WEB, None, Some("sid-1"))
            .await
            .unwrap();
    }
    let sent = rp.tokens();
    let (first, second) = (&sent[2], &sent[3]);
    let verified = verify_logout_token(first, &keys, &rules).unwrap();
    replay
        .accept(verified, NOW)
        .expect("the first of a repeated jti");
    let verified =
        verify_logout_token(second, &keys, &rules).expect("it verifies: only its jti is old");
    let refused = replay
        .accept(verified, NOW)
        .expect_err("the second is a replay");
    assert_eq!(refused.error(), ReplayError::Replayed);
    assert_eq!(payload(first)["jti"], payload(second)["jti"]);
}

#[tokio::test]
async fn a_logout_token_signed_by_a_key_nobody_publishes_is_refused_until_it_is_published() {
    let rp = receiver().await;
    let idp = start_with(Some(&rp.url)).await;
    let control = idp.control();
    control.sign_with(meldframe_fake_idp::Key::B);
    control
        .deliver_logout(WEB, None, Some("sid-1"))
        .await
        .unwrap();
    let rules = LogoutRules::new(idp.issuer(), WEB, NOW).unwrap();
    let before = jwks(&idp).await;
    let refused = verify_logout_token(&rp.tokens()[0], &before, &rules).map(|_| ());
    assert_eq!(refused, Err(LogoutError::Token(VerifyError::UnknownKid)));
    control.publish(&[meldframe_fake_idp::Key::A, meldframe_fake_idp::Key::B]);
    let after = jwks(&idp).await;
    assert!(verify_logout_token(&rp.tokens()[0], &after, &rules).is_ok());
}
