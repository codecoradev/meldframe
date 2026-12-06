//! The grant half of the bearer resolver (ADR-0022, slice 15c) over a grant table in memory and a clock the test moves:
//! a first token makes one pending grant, an approval lets the next call in as `agent:<grant id>` within the cap and
//! the tiers of the token, and the table is read on every call, so a revoke, a deny rule or a disabled person takes
//! effect on the very next one.

mod common;

use common::*;
use meldframe_auth::{AuthError, Denial};
use meldframe_http_agents::TierMode;
use meldframe_identity::{GrantState, IdentityStore, TierCap};
use meldframe_module::RiskTier;

fn denial(error: &AuthError) -> Denial {
    match error {
        AuthError::Denied(d) => *d,
        other => panic!("expected a denial, got {other:?}"),
    }
}

#[tokio::test]
async fn a_first_token_makes_one_pending_grant_and_never_a_second() {
    let w = world().await;
    for _ in 0..3 {
        let (error, codes) = w.refused(&w.token()).await;
        assert_eq!(denial(&error), Denial::GrantPending);
        assert_eq!(codes, ["grant_pending"]);
    }
    let grants = w.grants();
    assert_eq!(grants.len(), 1, "{grants:?}");
    assert_eq!(grants[0].state, GrantState::Pending);
    assert_eq!(grants[0].client.as_str(), AGENT);
    assert_eq!(
        grants[0].cap,
        TierCap::read_only(),
        "a new grant reaches Read only"
    );
    assert_eq!(grants[0].person, w.person.person.id);
    assert_eq!(grants[0].workspace, w.person.workspace);
}

#[tokio::test]
async fn calls_that_race_make_one_grant() {
    let w = world().await;
    let token = w.token();
    let results = tokio::join!(
        w.call(&token),
        w.call(&token),
        w.call(&token),
        w.call(&token),
        w.call(&token),
        w.call(&token)
    );
    for r in [
        &results.0, &results.1, &results.2, &results.3, &results.4, &results.5,
    ] {
        assert!(matches!(r, Err(AuthError::Denied(Denial::GrantPending))));
    }
    assert_eq!(w.grants().len(), 1);
}

#[tokio::test]
async fn an_approved_grant_is_the_agent_of_that_grant_in_the_persons_workspace() {
    let w = world().await;
    let grant = w
        .active(TierCap::of(&[RiskTier::Read, RiskTier::Change]))
        .await;
    let who = w
        .call(&w.token())
        .await
        .expect("an active grant lets the call in");
    let principal = who.principal();
    assert!(
        principal.as_person().is_none(),
        "the kind is the credential's: an agent"
    );
    assert_eq!(principal.actor, grant.actor());
    assert_eq!(
        principal.grant_id().map(|id| format!("agent:{id}")),
        Some(grant.actor())
    );
    assert_eq!(principal.workspace, w.person.workspace.as_str());
    assert!(principal.may(RiskTier::Read));
    assert!(principal.may(RiskTier::Change));
    assert!(!principal.may(RiskTier::Delete), "the cap is the ceiling");
    assert_eq!(
        who.expires_at_ms(),
        Some((NOW + HOUR) * 1000),
        "a socket opened with the token ends at its exp"
    );
    assert!(
        w.codes().is_empty(),
        "a good call tells the observer nothing"
    );
}

#[tokio::test]
async fn the_cap_is_a_ceiling_whatever_the_token_says() {
    let w = world().await;
    w.active(TierCap::read_only()).await;
    let who = w.call(&w.token()).await.unwrap();
    assert!(who.principal().may(RiskTier::Read));
    assert!(!who.principal().may(RiskTier::Change));
    assert!(!who.principal().may(RiskTier::Delete));
}

#[tokio::test]
async fn with_tier_words_required_the_token_narrows_the_cap_and_never_widens_it() {
    let w = world_in(TierMode::Required).await;
    let both = ["meldframe:read", "meldframe:change"];
    let (error, _) = w.refused(&w.token_of(AGENT, SUB, &both, RESOURCE)).await;
    assert_eq!(denial(&error), Denial::GrantPending);
    let id = w.grant(AGENT).unwrap().id;
    w.approve(
        &id,
        TierCap::of(&[RiskTier::Read, RiskTier::Change, RiskTier::Delete]),
    );

    let who = w
        .call(&w.token_of(AGENT, SUB, &both, RESOURCE))
        .await
        .unwrap();
    assert!(who.principal().may(RiskTier::Read) && who.principal().may(RiskTier::Change));
    assert!(
        !who.principal().may(RiskTier::Delete),
        "the token did not name Delete"
    );

    let read = w.token_of(AGENT, SUB, &["meldframe:read"], RESOURCE);
    let who = w.call(&read).await.unwrap();
    assert!(who.principal().may(RiskTier::Read));
    assert!(!who.principal().may(RiskTier::Change));
}

#[tokio::test]
async fn a_token_that_names_a_tier_above_the_cap_gets_the_cap() {
    let w = world_in(TierMode::Required).await;
    let (error, _) = w.refused(&w.token_of(AGENT, SUB, ALL, RESOURCE)).await;
    assert_eq!(denial(&error), Denial::GrantPending);
    let id = w.grant(AGENT).unwrap().id;
    w.approve(&id, TierCap::read_only());
    let who = w
        .call(&w.token_of(AGENT, SUB, ALL, RESOURCE))
        .await
        .unwrap();
    assert!(who.principal().may(RiskTier::Read));
    assert!(!who.principal().may(RiskTier::Change) && !who.principal().may(RiskTier::Delete));
}

#[tokio::test]
async fn the_table_is_read_on_every_call_so_a_revoke_takes_effect_at_once() {
    let w = world().await;
    let grant = w.active(TierCap::read_only()).await;
    let token = w.token();
    assert!(w.call(&token).await.is_ok());
    w.revoke(&grant.id);
    // The same token, a moment later, still unexpired and still signed by the provider.
    for _ in 0..2 {
        let (error, codes) = w.refused(&token).await;
        assert_eq!(denial(&error), Denial::GrantRevoked);
        assert_eq!(codes, ["grant_revoked"]);
    }
    w.time.advance(1);
    // A token the provider issues after the revoke, from a refresh token it has not yet revoked, stays refused while
    // the revoke is not confirmed: it looks like a consent and is not one.
    let (error, _) = w.refused(&w.token()).await;
    assert_eq!(denial(&error), Denial::GrantRevoked);
    assert_eq!(
        w.grants().len(),
        1,
        "no new pending grant while the revoke is unconfirmed"
    );
}

#[tokio::test]
async fn after_a_confirmed_revoke_an_old_token_stays_refused_and_a_later_one_asks_again() {
    let w = world().await;
    let grant = w.active(TierCap::read_only()).await;
    let old = w.token();
    w.time.advance(10);
    w.revoke(&grant.id);
    w.confirm(&grant.id);
    let (error, _) = w.refused(&old).await;
    assert_eq!(denial(&error), Denial::GrantRevoked);

    // A token issued within the 60 seconds of leeway after the confirmation is held back too.
    w.time.advance(30);
    let (error, _) = w.refused(&w.token()).await;
    assert_eq!(denial(&error), Denial::GrantRevoked, "inside the leeway");

    // A token issued after it is a new consent: a new pending grant, never the old active one.
    w.time.advance(MINUTE + 1);
    let (error, codes) = w.refused(&w.token()).await;
    assert_eq!(denial(&error), Denial::GrantPending);
    assert_eq!(codes, ["grant_pending"]);
    let grants = w.grants();
    assert_eq!(grants.len(), 2);
    assert_eq!(grants[1].state, GrantState::Pending);
    assert_ne!(grants[0].id, grants[1].id);
    assert!(
        grants[1].not_before_ms.is_some(),
        "the new grant carries the bound"
    );
    // The old token is still refused when the new grant is approved: it never acts as the new grant.
    w.approve(&grants[1].id, TierCap::read_only());
    let (error, _) = w.refused(&old).await;
    assert_eq!(denial(&error), Denial::GrantRevoked);
    // The approval of a pair that was revoked once is itself a bound: the token of the moment it was approved, with the
    // leeway, is held back, and the agent's next refreshed token goes on.
    let (error, _) = w.refused(&w.token()).await;
    assert_eq!(denial(&error), Denial::GrantRevoked);
    w.time.advance(MINUTE + 1);
    assert!(w.call(&w.token()).await.is_ok());
}

#[tokio::test]
async fn allow_again_lets_a_later_token_in_and_holds_back_an_earlier_one() {
    let w = world().await;
    let grant = w.active(TierCap::read_only()).await;
    let old = w.token();
    w.time.advance(5);
    w.revoke(&grant.id);
    w.time.advance(5);
    let (error, _) = w.refused(&w.token()).await;
    assert_eq!(denial(&error), Denial::GrantRevoked);

    w.time.advance(5);
    w.allow_again(&grant.id, TierCap::of(&[RiskTier::Read, RiskTier::Change]));
    // The token the agent had before the person pressed Allow again is held back by the bound: the person's act is
    // the bound, and the leeway is added to it.
    let (error, _) = w.refused(&old).await;
    assert_eq!(denial(&error), Denial::GrantRevoked);
    let (error, _) = w.refused(&w.token()).await;
    assert_eq!(
        denial(&error),
        Denial::GrantRevoked,
        "a token inside the leeway of the act"
    );
    w.time.advance(MINUTE + 1);
    let who = w
        .call(&w.token())
        .await
        .expect("a refreshed token is let in");
    assert!(who.principal().may(RiskTier::Change));
}

#[tokio::test]
async fn a_denied_grant_stays_denied() {
    let w = world().await;
    let (_, _) = w.refused(&w.token()).await;
    let id = w.grant(AGENT).unwrap().id;
    w.store
        .lock()
        .unwrap()
        .deny_grant(&w.person.person.id, &id, w.time.ms())
        .unwrap();
    w.time.advance(2 * HOUR);
    let (error, codes) = w.refused(&w.token()).await;
    assert_eq!(denial(&error), Denial::GrantRevoked);
    assert_eq!(codes, ["grant_revoked"]);
    assert_eq!(w.grants().len(), 1);
}

#[tokio::test]
async fn a_disabled_person_has_no_agents() {
    let w = world().await;
    w.active(TierCap::read_only()).await;
    assert!(w.call(&w.token()).await.is_ok());
    w.store
        .lock()
        .unwrap()
        .disable(&w.person.person.id, w.time.ms())
        .unwrap();
    let (error, codes) = w.refused(&w.token()).await;
    assert_eq!(denial(&error), Denial::GrantRevoked);
    assert_eq!(codes, ["grant_revoked"]);
}

#[tokio::test]
async fn each_client_has_a_grant_of_its_own() {
    let w = world().await;
    w.active(TierCap::read_only()).await;
    let other = w.token_of(OTHER_AGENT, SUB, ALL, RESOURCE);
    let (error, _) = w.refused(&other).await;
    assert_eq!(
        denial(&error),
        Denial::GrantPending,
        "another client is not let in by this one's grant"
    );
    assert_eq!(w.grants().len(), 2);
    assert!(w.call(&w.token()).await.is_ok());
}

#[tokio::test]
async fn a_person_cannot_hold_more_than_the_cap_of_pending_grants() {
    let w = world().await;
    let mut limited = false;
    for n in 0..(meldframe_identity::MAX_GRANTS_PER_PERSON + 2) {
        let token = w.token_of(&format!("client-{n}"), SUB, ALL, RESOURCE);
        let (error, codes) = w.refused(&token).await;
        match denial(&error) {
            Denial::GrantPending => assert_eq!(codes, ["grant_pending"]),
            Denial::GrantLimit => {
                limited = true;
                assert_eq!(codes, ["grant_limit"]);
            }
            other => panic!("{other:?}"),
        }
    }
    assert!(limited);
    assert_eq!(w.grants().len(), meldframe_identity::MAX_GRANTS_PER_PERSON);
}

#[tokio::test]
async fn a_grant_is_read_on_every_call_across_a_day() {
    let w = world().await;
    w.active(TierCap::read_only()).await;
    for _ in 0..3 {
        w.time.advance(7 * HOUR);
        assert!(w.call(&w.token()).await.is_ok());
    }
    let id = w.grant(AGENT).unwrap().id;
    w.revoke(&id);
    let (error, _) = w.refused(&w.token()).await;
    assert_eq!(denial(&error), Denial::GrantRevoked);
}
