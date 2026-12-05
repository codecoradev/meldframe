//! Every switch of the fake, and the clocks, asked of a whole sign-in: what the client says for each, and that the
//! failure goes away when the switch does.

mod common;

use common::stub::{self};
use common::*;
use meldframe_fake_idp::{Fault, Key};
use meldframe_http_oidc::{
    Cause, FRESH_SECS, OidcClient, OidcError, REFETCH_SECS, STALE_SECS, SignedIn,
};
use meldframe_oidc::{IdTokenError, LEEWAY_SECS, VerifyError};
use std::time::Duration;

fn token_refused(error: VerifyError) -> OidcError {
    OidcError::Token(IdTokenError::Token(error))
}

fn short(issuer: &str, time: &Time, millis: u64) -> OidcClient {
    let settings = settings_for(issuer)
        .timeout(Duration::from_millis(millis))
        .unwrap();
    client_with(settings, time)
}

/// A code from the fake that is ready to be exchanged, with the client that asked for it.
async fn ready(time: &Time) -> (meldframe_fake_idp::FakeIdp, OidcClient, Back) {
    let idp = start(time).await;
    let client = client(idp.issuer(), time);
    let back = back_from_login(&client, idp.issuer(), time.now()).await;
    (idp, client, back)
}

#[tokio::test]
async fn the_good_sign_in_is_the_baseline() {
    let time = Time::at(NOW);
    let (_idp, client, back) = ready(&time).await;
    let who: SignedIn = client.sign_in(&back.code, &back.redeemed).await.unwrap();
    assert_eq!(who.subject(), "gh_person_1");
}

#[tokio::test]
async fn a_provider_that_is_down_is_unreachable_and_a_code_it_never_saw_is_good_when_it_is_back() {
    let time = Time::at(NOW);
    let (idp, client, back) = ready(&time).await;
    idp.control().set(Fault::Down, true);
    let error = err(client.sign_in(&back.code, &back.redeemed).await);
    assert_eq!(error, OidcError::Unavailable(Cause::Unreachable));
    assert_eq!(error.refusal(), Some("unavailable"));
    assert_eq!(error.login_error(), "unavailable");
    // The caller may try the same code again: the provider never saw it.
    idp.control().set(Fault::Down, false);
    assert!(client.sign_in(&back.code, &back.redeemed).await.is_ok());
}

#[tokio::test]
async fn a_provider_that_is_down_from_the_start_is_an_outage_that_is_retried_after_five_seconds() {
    let time = Time::at(NOW);
    let idp = start(&time).await;
    idp.control().set(Fault::Down, true);
    let client = client(idp.issuer(), &time);
    assert_eq!(
        err(client.discovery().await),
        OidcError::Unavailable(Cause::Unreachable)
    );
    assert_eq!(client.requests_made(), 1);
    let attempt = attempt(NOW);
    assert_eq!(
        err(client.authorization_url(&attempt).await),
        OidcError::Unavailable(Cause::Backoff)
    );
    assert_eq!(
        client.requests_made(),
        1,
        "no second call inside five seconds"
    );
    idp.control().set(Fault::Down, false);
    time.advance(5);
    client.discovery().await.expect("the provider is back");
}

#[tokio::test]
async fn a_provider_that_answers_500_with_nothing_is_a_server_error_at_every_step() {
    let time = Time::at(NOW);
    // Before anything is held.
    let idp = start(&time).await;
    idp.control().set(Fault::Empty500, true);
    let fresh = client(idp.issuer(), &time);
    assert_eq!(
        err(fresh.discovery().await),
        OidcError::Unavailable(Cause::Server)
    );
    // At the token endpoint, with the discovery document held.
    idp.control().set(Fault::Empty500, false);
    let client = client(idp.issuer(), &time);
    let back = back_from_login(&client, idp.issuer(), NOW).await;
    idp.control().set(Fault::Empty500, true);
    let error = err(client.sign_in(&back.code, &back.redeemed).await);
    assert_eq!(error, OidcError::Unavailable(Cause::Server));
    assert_eq!(error.refusal(), Some("unavailable"));
    // The key set, with the token endpoint good: a stub, because the fake's switch is for all of its endpoints.
    let served = Served::start(&[Key::A]).await;
    served.answer_keys(|| stub::reply(500, &[], b""));
    served.answer_token(|| {
        let body = serde_json::json!({"access_token": "t", "token_type": "Bearer", "id_token": token_naming("fake-key-a")});
        stub::json(200, &body.to_string())
    });
    let time = Time::at(NOW);
    let client = common::client(served.issuer(), &time);
    let error = err(client
        .sign_in("c", &offline_redeemed(served.issuer(), NOW))
        .await);
    assert_eq!(error, OidcError::Unavailable(Cause::Server));
    assert_eq!(served.token_requests(), 1);
}

#[tokio::test]
async fn each_token_that_breaks_a_rule_is_refused_as_a_token_and_never_as_an_outage() {
    for (fault, want) in [
        (Fault::WrongIssuer, VerifyError::BadIssuer),
        (Fault::WrongAudience, VerifyError::BadAudience),
        (Fault::Expired, VerifyError::Expired),
        (Fault::BadSignature, VerifyError::BadSignature),
        (Fault::WrongType, VerifyError::BadTyp),
    ] {
        let time = Time::at(NOW);
        let (idp, client, back) = ready(&time).await;
        idp.control().set(fault, true);
        let error = err(client.sign_in(&back.code, &back.redeemed).await);
        assert_eq!(error, token_refused(want), "{fault:?}");
        assert_eq!(error.login_error(), "token", "{fault:?}");
        assert_eq!(
            error.refusal(),
            None,
            "{fault:?}: a bad token is not an outage"
        );
        assert!(!error.is_outage());
        // Off again, a new login is good.
        idp.control().set(fault, false);
        let back = back_from_login(&client, idp.issuer(), NOW).await;
        assert!(
            client.sign_in(&back.code, &back.redeemed).await.is_ok(),
            "{fault:?}"
        );
    }
}

#[tokio::test]
async fn a_slow_provider_is_waited_for_up_to_the_limit_and_not_past_it() {
    let time = Time::at(NOW);
    let idp = start(&time).await;
    idp.control().slow(Duration::from_millis(150));
    let client = short(idp.issuer(), &time, 1500);
    client.discovery().await.expect("slow but in time");
    idp.control().slow(Duration::from_secs(3));
    let client = short(idp.issuer(), &time, 300);
    let started = std::time::Instant::now();
    assert_eq!(
        err(client.discovery().await),
        OidcError::Unavailable(Cause::Timeout)
    );
    assert!(started.elapsed() < Duration::from_millis(1500));
    // At the token endpoint, with the document held: one request, a timeout, and the code still the person's.
    idp.control().slow(Duration::ZERO);
    let client = short(idp.issuer(), &time, 300);
    let back = back_from_login(&client, idp.issuer(), NOW).await;
    idp.control().slow(Duration::from_secs(3));
    let before = client.requests_made();
    assert_eq!(
        err(client.sign_in(&back.code, &back.redeemed).await),
        OidcError::Unavailable(Cause::Timeout)
    );
    assert_eq!(client.requests_made(), before + 1);
}

#[tokio::test]
async fn a_provider_clock_that_is_ahead_or_behind_is_forgiven_by_the_leeway_and_not_by_a_second_more()
 {
    for (skew, want) in [
        (0i64, None),
        (LEEWAY_SECS as i64, None),
        (
            LEEWAY_SECS as i64 + 1,
            Some(token_refused(VerifyError::IssuedInFuture)),
        ),
        (2 * 3600, Some(token_refused(VerifyError::IssuedInFuture))),
        (-(LEEWAY_SECS as i64), None),
        (
            -(LEEWAY_SECS as i64) - 1,
            Some(OidcError::Token(IdTokenError::NotForThisAttempt)),
        ),
        // A provider that is hours behind writes a token that has expired by our clock.
        (-2 * 3600, Some(token_refused(VerifyError::Expired))),
    ] {
        let time = Time::at(NOW);
        let (idp, client, back) = ready(&time).await;
        idp.control().skew(skew);
        let got = client.sign_in(&back.code, &back.redeemed).await;
        match want {
            None => assert!(got.is_ok(), "skew {skew}: {got:?}"),
            Some(want) => assert_eq!(err(got), want, "skew {skew}"),
        }
    }
}

#[tokio::test]
async fn a_client_clock_that_is_wrong_refuses_the_token_by_the_same_rules() {
    // The client is two hours ahead of the provider: the token it gets has expired.
    let time = Time::at(NOW);
    let (_idp, client, back) = ready(&time).await;
    time.set_client_only(NOW + 2 * 3600);
    assert_eq!(
        err(client.sign_in(&back.code, &back.redeemed).await),
        token_refused(VerifyError::Expired)
    );
    // Two hours behind: the token was issued in the future.
    let (_idp, client, back) = ready(&time).await;
    time.set_client_only(NOW - 2 * 3600);
    assert_eq!(
        err(client.sign_in(&back.code, &back.redeemed).await),
        token_refused(VerifyError::IssuedInFuture)
    );
}

#[tokio::test]
async fn a_key_rotation_between_two_sign_ins_costs_the_second_one_a_retry_and_no_more() {
    let time = Time::at(NOW);
    let idp = start(&time).await;
    let client = client(idp.issuer(), &time);
    login(&client, &idp, &time).await.expect("key A");
    // The provider moves to key B (and keeps A published, as a rotation does).
    idp.control().publish(&[Key::A, Key::B]);
    idp.control().sign_with(Key::B);
    time.advance(1);
    let error = err(login(&client, &idp, &time).await);
    assert_eq!(
        error,
        OidcError::Unavailable(Cause::Backoff),
        "the set held has not seen key B and was fetched a second ago"
    );
    assert_eq!(error.refusal(), Some("unavailable"));
    // The person tries again after the minute: the set is fetched, and has B.
    time.advance(REFETCH_SECS);
    let who = login(&client, &idp, &time)
        .await
        .expect("key B after the minute");
    assert_eq!(who.subject(), "gh_person_1");
    // From then on key B is held and nothing is fetched for it.
    let before = client.requests_made();
    login(&client, &idp, &time).await.unwrap();
    assert_eq!(
        client.requests_made(),
        before + 1,
        "a token request and nothing else"
    );
}

#[tokio::test]
async fn a_rotation_after_the_set_has_aged_an_hour_costs_nothing() {
    let time = Time::at(NOW);
    let idp = start(&time).await;
    let client = client(idp.issuer(), &time);
    login(&client, &idp, &time).await.unwrap();
    idp.control().publish(&[Key::B]);
    idp.control().sign_with(Key::B);
    time.advance(FRESH_SECS);
    login(&client, &idp, &time)
        .await
        .expect("the set is fetched again at the hour");
}

#[tokio::test]
async fn an_unknown_key_then_a_rotation_is_refused_as_unknown_and_then_accepted() {
    let time = Time::at(NOW);
    let idp = start(&time).await;
    let client = client(idp.issuer(), &time);
    login(&client, &idp, &time).await.unwrap();
    // The provider signs with B before it publishes B (a provider that rotates in the wrong order).
    idp.control().sign_with(Key::B);
    time.advance(REFETCH_SECS);
    let error = err(login(&client, &idp, &time).await);
    assert_eq!(
        error,
        token_refused(VerifyError::UnknownKid),
        "the set was just fetched and has no B"
    );
    assert_eq!(error.login_error(), "token");
    // It publishes B. Inside the minute the client does not look; after it, it does.
    idp.control().publish(&[Key::A, Key::B]);
    time.advance(REFETCH_SECS - 1);
    assert_eq!(
        err(login(&client, &idp, &time).await),
        OidcError::Unavailable(Cause::Backoff)
    );
    time.advance(1);
    login(&client, &idp, &time)
        .await
        .expect("B is published now");
}

#[tokio::test]
async fn a_key_that_was_retired_stops_verifying_after_the_next_fetch() {
    let time = Time::at(NOW);
    let idp = start(&time).await;
    let client = client(idp.issuer(), &time);
    login(&client, &idp, &time).await.unwrap();
    // The provider retires A and signs with B; a token that is still signed with A is then refused.
    idp.control().publish(&[Key::B]);
    time.advance(FRESH_SECS);
    idp.control().sign_with(Key::B);
    login(&client, &idp, &time).await.expect("B");
    idp.control().sign_with(Key::A);
    assert_eq!(
        err(login(&client, &idp, &time).await),
        OidcError::Unavailable(Cause::Backoff)
    );
    time.advance(REFETCH_SECS);
    assert_eq!(
        err(login(&client, &idp, &time).await),
        token_refused(VerifyError::UnknownKid)
    );
}

#[tokio::test]
async fn the_endpoints_are_served_stale_through_an_outage_of_a_day_and_not_after() {
    let time = Time::at(NOW);
    let idp = start(&time).await;
    let client = client(idp.issuer(), &time);
    login(&client, &idp, &time).await.unwrap();
    idp.control().set(Fault::Down, true);
    // Two hours on, with the provider down: the held document still builds the URL of the browser's trip.
    time.advance(2 * FRESH_SECS);
    let attempt = attempt(time.now());
    let url = client
        .authorization_url(&attempt)
        .await
        .expect("served stale");
    assert!(url.starts_with(&idp.url("/authorize")));
    // At the day it is gone.
    time.set(NOW + STALE_SECS);
    let error = err(client.authorization_url(&attempt).await);
    assert!(error.is_outage(), "{error:?}");
    time.advance(REFETCH_SECS);
    assert_eq!(
        err(client.authorization_url(&attempt).await),
        OidcError::Unavailable(Cause::Unreachable)
    );
    idp.control().set(Fault::Down, false);
    time.advance(REFETCH_SECS);
    client
        .authorization_url(&attempt)
        .await
        .expect("the provider is back");
}

#[tokio::test]
async fn the_authorization_url_is_the_one_the_fake_accepts_and_carries_nothing_secret() {
    let time = Time::at(NOW);
    let idp = start(&time).await;
    let client = client(idp.issuer(), &time);
    let attempt = attempt(NOW);
    let url = client.authorization_url(&attempt).await.unwrap();
    assert!(!url.contains(SECRET));
    assert!(
        !url.contains(attempt.verifier().expose()),
        "only the challenge goes to the browser"
    );
    let query = url.split_once('?').unwrap().1;
    let params: std::collections::HashMap<String, String> =
        serde_urlencoded::from_str::<Vec<(String, String)>>(query)
            .unwrap()
            .into_iter()
            .collect();
    assert_eq!(params["response_type"], "code");
    assert_eq!(params["client_id"], WEB);
    assert_eq!(params["redirect_uri"], REDIRECT);
    assert_eq!(params["scope"], "openid profile");
    assert_eq!(params["code_challenge_method"], "S256");
    assert_eq!(params["code_challenge"], attempt.challenge());
    assert_eq!(params["state"], attempt.state());
    assert_eq!(params["nonce"], attempt.nonce());
    assert!(!params.contains_key("client_secret") && !params.contains_key("resource"));
}
