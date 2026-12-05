//! The limits on the token endpoint's answer (size, time, a dead connection, a redirect), a wrong client secret and a
//! wrong redirect address, and that nothing the exchange holds is printed.

mod common;

use common::stub::{self, Answer};
use common::*;
use meldframe_http_oidc::{Cause, MAX_REPLY, OidcError, Refusal, Settings};
use serde_json::json;
use std::time::Duration;

#[tokio::test]
async fn a_token_response_of_exactly_the_limit_is_read_and_one_byte_more_is_not() {
    let core =
        json!({"access_token": "t", "token_type": "Bearer", "id_token": "a.b.c"}).to_string();
    for (len, ok) in [(MAX_REPLY, true), (MAX_REPLY + 1, false)] {
        let mut body = core.clone().into_bytes();
        body.resize(len, b' ');
        let error =
            answered(move || stub::reply(200, &[("Content-Type", "application/json")], &body))
                .await;
        if ok {
            assert!(matches!(error, OidcError::Token(_)), "{error:?}");
        } else {
            assert_eq!(error, OidcError::Unavailable(Cause::TooLarge));
        }
    }
}

#[tokio::test]
async fn a_token_endpoint_that_does_not_answer_is_one_request_and_a_timeout() {
    let (served, client, redeemed, _) = scripted(|| Answer::Hang).await;
    let started = std::time::Instant::now();
    let error = err(client.sign_in("c", &redeemed).await);
    assert_eq!(error, OidcError::Unavailable(Cause::Timeout));
    assert!(started.elapsed() < Duration::from_millis(2000));
    assert_eq!(served.token_requests(), 1, "a code is never sent twice");
    assert_eq!(error.refusal(), Some("unavailable"));
}

#[tokio::test]
async fn a_token_endpoint_that_answers_a_byte_at_a_time_is_cut_off() {
    let body =
        json!({"access_token": "t", "token_type": "Bearer", "id_token": "a.b.c"}).to_string();
    let head = format!(
        "HTTP/1.1 200 X\r\nContent-Type: application/json\r\nContent-Length: {}\r\n\r\n",
        body.len()
    );
    let error = answered(move || Answer::BodyTrickle {
        head: head.clone().into_bytes(),
        body: body.clone().into_bytes(),
        pause: Duration::from_millis(15),
    })
    .await;
    assert_eq!(error, OidcError::Unavailable(Cause::Timeout));
}

#[tokio::test]
async fn a_connection_that_dies_is_unreachable_and_the_code_is_not_sent_again() {
    for answer in [
        (|| Answer::Close) as fn() -> Answer,
        || Answer::Raw(b"garbage".to_vec()),
        || Answer::Raw(b"HTTP/1.1 200 X\r\nContent-Length: 50\r\n\r\n{".to_vec()),
    ] {
        let error = answered(answer).await;
        assert_eq!(error, OidcError::Unavailable(Cause::Unreachable));
    }
}

#[tokio::test]
async fn a_redirect_from_the_token_endpoint_takes_the_secret_nowhere() {
    let elsewhere = stub::Stub::start(|_| stub::json(200, "{}")).await;
    let location = elsewhere.url("/collect");
    let (served, client, redeemed, _) =
        scripted(move || stub::reply(307, &[("Location", &location)], b"")).await;
    let error = err(client.sign_in("c", &redeemed).await);
    assert_eq!(error, OidcError::Unavailable(Cause::Redirect));
    assert_eq!(served.token_requests(), 1);
    assert_eq!(
        elsewhere.count(),
        0,
        "a 307 would send the same POST, secret and all, to the other address"
    );
}

#[tokio::test]
async fn a_wrong_client_secret_is_a_refused_client_and_not_an_outage() {
    let time = Time::at(NOW);
    let idp = start(&time).await;
    let settings = Settings::new(idp.issuer(), WEB, "not-the-secret", REDIRECT).unwrap();
    let client = client_with(settings, &time);
    let back = back_from_login(&client, idp.issuer(), NOW).await;
    let error = err(client.sign_in(&back.code, &back.redeemed).await);
    assert_eq!(error, refused(Refusal::InvalidClient));
    assert_eq!(error.login_error(), "exchange");
    assert_eq!(error.refusal(), None);
}

#[tokio::test]
async fn a_redirect_address_that_is_not_the_registered_one_is_a_refused_grant() {
    let time = Time::at(NOW);
    let idp = start(&time).await;
    let right = client(idp.issuer(), &time);
    let back = back_from_login(&right, idp.issuer(), NOW).await;
    let other = Settings::new(
        idp.issuer(),
        WEB,
        SECRET,
        "https://meldframe.example/v1/auth/other",
    )
    .unwrap();
    let error = err(client_with(other, &time)
        .sign_in(&back.code, &back.redeemed)
        .await);
    assert_eq!(error, refused(Refusal::InvalidGrant));
}

#[tokio::test]
async fn nothing_the_exchange_holds_is_printed() {
    let time = Time::at(NOW);
    let idp = start(&time).await;
    let client = client(idp.issuer(), &time);
    let back = back_from_login(&client, idp.issuer(), NOW).await;
    let who = client.sign_in(&back.code, &back.redeemed).await.unwrap();
    let verifier = back.redeemed.verifier().expose().to_owned();
    let shown = format!("{who:?} {client:?} {:?}", client.settings());
    for secret in [
        SECRET,
        back.code.as_str(),
        verifier.as_str(),
        "gh_person_1",
        "Test Person",
    ] {
        assert!(!shown.contains(secret), "{secret} in {shown}");
    }
    assert!(shown.contains("redacted"));
    // And not in the errors of a failed one.
    let error = err(client.sign_in(&back.code, &back.redeemed).await);
    let shown = format!("{error} {error:?}");
    for secret in [SECRET, back.code.as_str(), verifier.as_str()] {
        assert!(!shown.contains(secret), "{secret} in {shown}");
    }
}
