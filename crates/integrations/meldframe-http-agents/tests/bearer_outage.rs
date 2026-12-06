//! When the resolver cannot say (ADR-0022, slice 15c): a provider that is out of reach or a grant table that fails is an
//! outage, which the transport answers as a retryable 503 with no challenge, and never as a wrong token (a client that
//! is told its token is wrong sends the person round authorization again for nothing). Nothing is let in and nothing is
//! written while the resolver cannot say.

mod common;

use common::*;
use meldframe_auth::AuthError;
use meldframe_fake_idp::Fault;
use meldframe_identity::TierCap;
use std::time::Duration;

fn unavailable(error: &AuthError) {
    assert!(
        matches!(error, AuthError::Unavailable(_)),
        "expected an outage, got {error:?}"
    );
}

#[tokio::test]
async fn a_provider_that_is_down_is_an_outage_not_a_bad_token() {
    let w = world().await;
    let token = w.token();
    w.idp.control().set(Fault::Down, true);
    let (error, codes) = w.refused(&token).await;
    unavailable(&error);
    assert_eq!(codes, ["keys_unavailable"]);
    assert!(w.grants().is_empty(), "an outage makes no grant");

    w.idp.control().set(Fault::Down, false);
    // The client backs off after a failure: the next try is a few seconds on, never a second token's worth of waiting.
    w.time.advance(MINUTE);
    let (error, codes) = w.refused(&token).await;
    assert!(matches!(error, AuthError::Denied(_)), "{error:?}");
    assert_eq!(codes, ["grant_pending"]);
}

#[tokio::test]
async fn a_provider_that_answers_500_is_an_outage() {
    let w = world().await;
    w.idp.control().set(Fault::Empty500, true);
    let (error, codes) = w.refused(&w.token()).await;
    unavailable(&error);
    assert_eq!(codes, ["keys_unavailable"]);
    assert!(w.grants().is_empty());
}

#[tokio::test]
async fn a_provider_that_is_too_slow_is_an_outage() {
    let w = world().await;
    w.idp.control().slow(Duration::from_secs(10));
    let (error, codes) = w.refused(&w.token()).await;
    unavailable(&error);
    assert_eq!(codes, ["keys_unavailable"]);
}

#[tokio::test]
async fn a_good_key_set_is_served_stale_for_a_day_when_the_provider_goes_away() {
    let w = world().await;
    w.active(TierCap::read_only()).await;
    assert!(w.call(&w.token()).await.is_ok());

    w.idp.control().set(Fault::Down, true);
    // Two hours on, the cached set is stale and cannot be fetched again: it is served, so an agent goes on working.
    w.time.advance(2 * HOUR);
    assert!(w.call(&w.token()).await.is_ok());
    w.time.advance(20 * HOUR);
    assert!(w.call(&w.token()).await.is_ok());

    // More than a day after the last good fetch the set is not trusted any more.
    w.time.advance(5 * HOUR);
    let (error, codes) = w.refused(&w.token()).await;
    unavailable(&error);
    assert_eq!(codes, ["keys_unavailable"]);
}

#[tokio::test]
async fn a_revoke_is_effective_while_the_provider_is_down() {
    let w = world().await;
    let grant = w.active(TierCap::read_only()).await;
    assert!(w.call(&w.token()).await.is_ok());
    w.idp.control().set(Fault::Down, true);
    w.revoke(&grant.id);
    // The keys come from the cache and the grant table is the revocation: the provider is not needed to refuse.
    let (error, codes) = w.refused(&w.token()).await;
    assert!(matches!(error, AuthError::Denied(_)), "{error:?}");
    assert_eq!(codes, ["grant_revoked"]);
}

#[tokio::test]
async fn a_grant_table_that_fails_is_an_outage_and_lets_nobody_in() {
    let w = world().await;
    w.active(TierCap::read_only()).await;
    assert!(w.call(&w.token()).await.is_ok());

    // A thread panics holding the lock of the store: every later call finds it poisoned, as a store whose connection
    // is gone would fail.
    let store = w.store.clone();
    let _ = std::thread::spawn(move || {
        let _held = store.lock().unwrap();
        panic!("the store fails");
    })
    .join();

    let (error, codes) = w.refused(&w.token()).await;
    unavailable(&error);
    assert_eq!(codes, ["identity_unavailable"]);
}

#[tokio::test]
async fn the_text_of_an_outage_repeats_nothing_of_the_token() {
    let w = world().await;
    let token = w.token();
    w.idp.control().set(Fault::Down, true);
    let (error, codes) = w.refused(&token).await;
    let said = format!("{error} {error:?} {codes:?}");
    assert!(!said.contains(&token));
    assert!(!said.contains(SUB));
    assert!(!said.contains(AGENT));
}
