//! The resolver bound to the index of live grants (ADR-0022, slice 16a): the identity of an active grant carries the
//! reference its sockets are bound to, the resolver says whether that reference is still current and which bus carries
//! its end, and a grant that has ended is refused at the very next call whether or not anything told the index.

mod common;

use common::*;
use meldframe_auth::{Authenticator, Denial, LiveGrants, RevocationBus, SessionRef};
use meldframe_identity::TierCap;
use std::sync::Arc;

fn live() -> Arc<LiveGrants> {
    Arc::new(LiveGrants::new(Arc::new(RevocationBus::new())))
}

#[tokio::test]
async fn an_active_grant_makes_an_identity_bound_to_its_grant() {
    let live = live();
    let w = world_bound(live.clone()).await;
    let grant = w.active(TierCap::read_only()).await;
    let who = w.call(&w.token()).await.expect("let in");
    let session = who.session().cloned().expect("a reference for its sockets");
    assert_eq!(session, LiveGrants::session(grant.id.as_str()));
    assert!(LiveGrants::owns(&session));
    assert!(w.resolver.is_current(&session));
    assert!(w.resolver.revocations().is_some());
}

#[tokio::test]
async fn ending_the_grant_in_the_index_ends_its_reference_and_tells_the_bus() {
    let live = live();
    let w = world_bound(live.clone()).await;
    let grant = w.active(TierCap::read_only()).await;
    let who = w.call(&w.token()).await.unwrap();
    let session = who.session().cloned().unwrap();
    let epoch = live.epoch();
    live.end(grant.id.as_str());
    assert!(!w.resolver.is_current(&session));
    assert!(live.epoch() > epoch);
}

#[tokio::test]
async fn the_table_decides_before_the_index_does() {
    let live = live();
    let w = world_bound(live.clone()).await;
    let grant = w.active(TierCap::read_only()).await;
    assert!(w.call(&w.token()).await.is_ok());
    // Revoked in the table, and the index was never told: the next call is still refused.
    w.revoke(&grant.id);
    let (error, codes) = w.refused(&w.token()).await;
    assert!(matches!(
        error,
        meldframe_auth::AuthError::Denied(Denial::GrantRevoked)
    ));
    assert_eq!(codes, ["grant_revoked"]);
}

#[tokio::test]
async fn a_reference_the_resolver_never_made_is_not_current() {
    let w = world_bound(live()).await;
    for text in ["", "grant:gnt_nope", "s", "h:abc"] {
        assert!(!w.resolver.is_current(&SessionRef::new(text)), "{text:?}");
    }
}

#[tokio::test]
async fn an_unbound_resolver_binds_nothing() {
    let w = world().await;
    w.active(TierCap::read_only()).await;
    let who = w.call(&w.token()).await.unwrap();
    assert!(who.session().is_none());
    assert!(w.resolver.revocations().is_none());
    assert!(!w.resolver.is_current(&SessionRef::new("grant:anything")));
}
