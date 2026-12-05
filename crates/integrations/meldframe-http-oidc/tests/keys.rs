//! The key set: what is fetched, how long it is kept, when it is fetched again, and what a bad one does. The clock is
//! the test's, so an hour and a day are one call each.

mod common;

use common::stub::{self, Answer};
use common::*;
use meldframe_fake_idp::Key;
use meldframe_http_oidc::{
    Cause, FIRST_RETRY_SECS, FRESH_SECS, MAX_REPLY, OidcError, REFETCH_SECS, STALE_SECS,
};
use meldframe_oidc::Lookup;
use std::sync::Arc;
use std::time::Duration;

#[test]
fn the_constants_are_the_ones_of_the_adr() {
    assert_eq!(
        (FRESH_SECS, STALE_SECS, REFETCH_SECS, FIRST_RETRY_SECS),
        (3600, 86_400, 60, 5)
    );
}

#[tokio::test]
async fn the_key_set_is_fetched_once_and_is_fresh_for_an_hour() {
    let (served, client, time) = with(&[Key::A]).await;
    let set = client.keys_for_token(&token_naming(A)).await.unwrap();
    assert!(found(&set, A));
    assert_eq!(served.key_requests(), 1);
    // The same set to the second, with no call, up to the last second of the hour.
    time.advance(FRESH_SECS - 1);
    let again = client.keys_for_token(&token_naming(A)).await.unwrap();
    assert!(Arc::ptr_eq(&set, &again));
    assert_eq!(served.key_requests(), 1);
    // At the hour it is fetched again, and the new set replaces it.
    time.advance(1);
    let fresh = client.keys_for_token(&token_naming(A)).await.unwrap();
    assert!(!Arc::ptr_eq(&set, &fresh));
    assert_eq!(served.key_requests(), 2);
}

#[tokio::test]
async fn the_request_for_the_key_set_is_a_plain_get_with_no_credential() {
    let (served, client, _) = with(&[Key::A]).await;
    client.keys(None).await.unwrap();
    let req = served
        .stub
        .requests()
        .into_iter()
        .find(|r| r.path == "/jwks.json")
        .unwrap();
    assert_eq!(req.method, "GET");
    assert_eq!(req.header("accept"), Some("application/json"));
    for name in ["authorization", "cookie", "content-type"] {
        assert!(req.header(name).is_none(), "{name}");
    }
}

#[tokio::test]
async fn a_stale_set_is_served_while_the_provider_cannot_be_reached_and_for_less_than_a_day() {
    let (served, client, time) = with(&[Key::A]).await;
    let first = client.keys_for_token(&token_naming(A)).await.unwrap();
    served.answer_keys(|| stub::reply(503, &[], b""));
    time.advance(FRESH_SECS);
    let stale = client.keys_for_token(&token_naming(A)).await.unwrap();
    assert!(Arc::ptr_eq(&first, &stale));
    assert_eq!(served.key_requests(), 2, "one attempt to refresh");
    // At most one attempt a minute while the provider is down.
    time.advance(REFETCH_SECS - 1);
    client.keys_for_token(&token_naming(A)).await.unwrap();
    assert_eq!(served.key_requests(), 2);
    time.advance(1);
    client.keys_for_token(&token_naming(A)).await.unwrap();
    assert_eq!(served.key_requests(), 3);
    // One second short of a day since it was fetched: still served. At the day: no.
    time.set(NOW + STALE_SECS - 1);
    let last = client.keys_for_token(&token_naming(A)).await.unwrap();
    assert!(Arc::ptr_eq(&first, &last));
    // At the day the set is no longer served: an outage, at once (the last attempt was a second ago) and after a
    // new attempt too.
    time.set(NOW + STALE_SECS);
    assert_eq!(
        err(client.keys_for_token(&token_naming(A)).await),
        outage(Cause::Backoff)
    );
    time.set(NOW + STALE_SECS + REFETCH_SECS);
    let error = err(client.keys_for_token(&token_naming(A)).await);
    assert_eq!(error, outage(Cause::Server));
    assert_eq!(error.refusal(), Some("unavailable"));
    // Once the provider is back the set is held again, as fresh.
    served.publish(&[Key::A]);
    time.advance(REFETCH_SECS);
    assert!(found(
        &client.keys_for_token(&token_naming(A)).await.unwrap(),
        A
    ));
}

#[tokio::test]
async fn every_way_the_provider_can_fail_serves_the_stale_set() {
    type Make = fn() -> Answer;
    let ways: Vec<(&str, Make)> = vec![
        ("503", || stub::reply(503, &[], b"")),
        ("500 with a body", || stub::json(500, r#"{"error":"boom"}"#)),
        ("404", || stub::reply(404, &[], b"")),
        ("closed", || Answer::Close),
        ("hang", || Answer::Hang),
        ("redirect", || {
            stub::reply(302, &[("Location", "http://127.0.0.1:1/jwks.json")], b"")
        }),
        ("html", || {
            stub::reply(200, &[("Content-Type", "text/html")], b"<html></html>")
        }),
        ("not json", || stub::json(200, "not json")),
        ("empty object", || stub::json(200, "{}")),
        ("no keys", || stub::json(200, r#"{"keys":[]}"#)),
        ("a key of the wrong kind", || {
            stub::json(200, r#"{"keys":[{"kty":"EC","kid":"e"}]}"#)
        }),
        ("duplicate member", || {
            stub::json(200, r#"{"keys":[],"keys":[]}"#)
        }),
        ("too large", || {
            stub::reply(
                200,
                &[("Content-Type", "application/json")],
                &vec![b' '; MAX_REPLY + 1],
            )
        }),
        ("gzip", || {
            stub::reply(
                200,
                &[
                    ("Content-Type", "application/json"),
                    ("Content-Encoding", "gzip"),
                ],
                b"{}",
            )
        }),
    ];
    for (name, way) in ways {
        let served = Served::start(&[Key::A]).await;
        let time = Time::at(NOW);
        let settings = settings_for(served.issuer())
            .timeout(Duration::from_millis(300))
            .unwrap();
        let client = client_with(settings, &time);
        let first = client.keys_for_token(&token_naming(A)).await.unwrap();
        served.answer_keys(way);
        time.advance(FRESH_SECS + 5);
        let again = client.keys_for_token(&token_naming(A)).await.expect(name);
        assert!(
            Arc::ptr_eq(&first, &again),
            "{name}: the held set is kept, not replaced by the bad one"
        );
        assert_eq!(served.key_requests(), 2, "{name}");
    }
}

#[tokio::test]
async fn nothing_held_and_the_provider_down_is_an_outage_tried_again_after_five_seconds() {
    let (served, client, time) = with(&[Key::A]).await;
    served.answer_keys(|| stub::reply(503, &[], b""));
    assert_eq!(err(client.keys(None).await), outage(Cause::Server));
    assert_eq!(served.key_requests(), 1);
    time.advance(FIRST_RETRY_SECS - 1);
    assert_eq!(err(client.keys(None).await), outage(Cause::Backoff));
    assert_eq!(served.key_requests(), 1);
    // The provider comes back: the next attempt, five seconds after the last, gets the set (a minute is not waited).
    served.publish(&[Key::A]);
    time.advance(1);
    let set = client.keys(None).await.unwrap();
    assert!(found(&set, A));
    assert_eq!(served.key_requests(), 2);
}

#[tokio::test]
async fn an_unknown_kid_is_a_refetch_at_most_once_a_minute() {
    let (served, client, time) = with(&[Key::A]).await;
    let first = client.keys_for_token(&token_naming(A)).await.unwrap();
    assert!(!found(&first, B));
    // The provider rotates. A token that names the new key, a second later: no call yet, and the answer is an outage
    // (the retry is the person's), not a refusal of the key.
    served.publish(&[Key::A, Key::B]);
    time.advance(1);
    assert_eq!(
        err(client.keys_for_token(&token_naming(B)).await),
        outage(Cause::Backoff)
    );
    assert_eq!(served.key_requests(), 1);
    // Tokens with the key that is held are not affected.
    assert!(found(
        &client.keys_for_token(&token_naming(A)).await.unwrap(),
        A
    ));
    // A minute after the fetch the set is fetched again, and now has the key.
    time.set(NOW + REFETCH_SECS - 1);
    assert_eq!(
        err(client.keys_for_token(&token_naming(B)).await),
        outage(Cause::Backoff)
    );
    time.set(NOW + REFETCH_SECS);
    let second = client.keys_for_token(&token_naming(B)).await.unwrap();
    assert!(found(&second, B) && found(&second, A));
    assert_eq!(served.key_requests(), 2);
}

#[tokio::test]
async fn a_flood_of_tokens_with_new_names_costs_one_request_a_minute() {
    let (served, client, time) = with(&[Key::A]).await;
    client.keys_for_token(&token_naming(A)).await.unwrap();
    for round in 0..3u64 {
        time.set(NOW + (round + 1) * REFETCH_SECS);
        for i in 0..40 {
            // A kid the provider does not publish: each asks, and the set the first of them fetched answers them all.
            let _ = client
                .keys_for_token(&token_naming(&format!("attacker-{round}-{i}")))
                .await;
        }
        assert_eq!(served.key_requests() as u64, round + 2, "round {round}");
    }
}

#[tokio::test]
async fn a_name_that_is_not_in_the_set_just_fetched_is_an_answer_and_not_a_retry() {
    let (served, client, time) = with(&[Key::A]).await;
    // Nothing held: the fetch is made, and the set it brings is returned although the token names a key it lacks.
    let set = client
        .keys_for_token(&token_naming("nobody"))
        .await
        .unwrap();
    assert!(matches!(set.get("nobody"), Lookup::Unknown));
    assert_eq!(served.key_requests(), 1);
    // The same token again, inside the minute: an outage, and no new call.
    time.advance(30);
    assert_eq!(
        err(client.keys_for_token(&token_naming("nobody")).await),
        outage(Cause::Backoff)
    );
    assert_eq!(served.key_requests(), 1);
}

#[tokio::test]
async fn a_key_the_provider_took_down_is_no_key_after_the_next_fetch() {
    let (served, client, time) = with(&[Key::A]).await;
    let held = client.keys_for_token(&token_naming(A)).await.unwrap();
    assert!(found(&held, A));
    served.publish(&[Key::B]);
    time.advance(FRESH_SECS);
    let set = client.keys_for_token(&token_naming(B)).await.unwrap();
    assert!(found(&set, B));
    assert!(
        matches!(set.get(A), Lookup::Unknown),
        "the retired key does not stay"
    );
}

#[tokio::test]
async fn a_burst_of_callers_costs_one_request() {
    let (served, client, _) = with(&[Key::A]).await;
    client.discovery().await.unwrap();
    served.answer_keys({
        let body = Served::set_of(&[Key::A]);
        move || {
            Answer::After(
                Duration::from_millis(300),
                Box::new(stub::reply(
                    200,
                    &[("Content-Type", "application/json")],
                    &body,
                )),
            )
        }
    });
    let mut calls = Vec::new();
    for _ in 0..24 {
        let client = client.clone();
        calls.push(tokio::spawn(async move {
            client.keys_for_token(&token_naming(A)).await
        }));
    }
    let mut sets = Vec::new();
    for call in calls {
        sets.push(call.await.unwrap().expect("every caller gets the set"));
    }
    assert_eq!(served.key_requests(), 1);
    assert!(sets.iter().all(|s| Arc::ptr_eq(s, &sets[0])));
}

#[tokio::test]
async fn a_burst_against_a_provider_that_is_down_costs_one_request_and_every_caller_is_told() {
    let (served, client, _) = with(&[Key::A]).await;
    client.discovery().await.unwrap();
    served.answer_keys(|| {
        Answer::After(
            Duration::from_millis(200),
            Box::new(stub::reply(503, &[], b"")),
        )
    });
    let mut calls = Vec::new();
    for _ in 0..24 {
        let client = client.clone();
        calls.push(tokio::spawn(async move { client.keys(None).await }));
    }
    for call in calls {
        let error = err(call.await.unwrap());
        assert!(
            matches!(
                error,
                OidcError::Unavailable(Cause::Server | Cause::Backoff)
            ),
            "{error:?}"
        );
        assert_eq!(error.refusal(), Some("unavailable"));
    }
    assert_eq!(served.key_requests(), 1);
}

#[tokio::test]
async fn a_burst_for_the_discovery_document_costs_one_request() {
    let served = Served::start(&[Key::A]).await;
    let time = Time::at(NOW);
    let client = client(served.issuer(), &time);
    let mut calls = Vec::new();
    for _ in 0..24 {
        let client = client.clone();
        calls.push(tokio::spawn(async move { client.discovery().await }));
    }
    for call in calls {
        call.await.unwrap().unwrap();
    }
    assert_eq!(served.stub.count_of("/.well-known/openid-configuration"), 1);
}
