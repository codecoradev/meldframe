//! What a person's decision does, over the HTTP seam with a real cookie authenticator, the bearer resolver of the agent
//! and one grant table: list, approve with a cap, deny, revoke and allow again, each followed by the agent's next call.

mod common;

use common::*;
use meldframe_auth::{Authenticator, LiveGrants};
use serde_json::json;

const NO_STORE: &str = "no-store";

fn no_store(a: &Answer) {
    assert_eq!(
        a.headers.get("cache-control").and_then(|v| v.to_str().ok()),
        Some(NO_STORE),
        "{a:?}"
    );
}

#[tokio::test]
async fn a_person_lists_approves_with_a_cap_and_the_agent_is_let_in_within_it() {
    let w = world().await;
    let pending = w.pending().await;

    let list = w.send(Ask::get("/v1/grants").page(ADA_COOKIE)).await;
    assert_eq!(list.status(), 200, "{list:?}");
    no_store(&list);
    let body = list.json();
    assert_eq!(body["total"], 1);
    let shown = &body["grants"][0];
    assert_eq!(shown["id"], pending.id.as_str());
    assert_eq!(shown["state"], "pending");
    assert_eq!(w.tiers(shown), ["read"]);
    assert!(shown.get("client").is_none() && shown.get("clientId").is_none());

    let cap = json!({"cap": ["read", "change"]}).to_string();
    let approved = w
        .send(
            Ask::post(&path(pending.id.as_str(), "approve"))
                .page(ADA_COOKIE)
                .body(&cap),
        )
        .await;
    assert_eq!(approved.status(), 200, "{approved:?}");
    no_store(&approved);
    let grant = &approved.json()["grant"];
    assert_eq!(grant["state"], "active");
    assert_eq!(w.tiers(grant), ["read", "change"]);

    let identity = w.call(&w.token()).await.expect("the agent is let in");
    let principal = identity.principal();
    assert_eq!(principal.actor, format!("agent:{}", pending.id.as_str()));
    assert_eq!(principal.workspace, w.ada.workspace.as_str());
    assert!(principal.may(READ) && principal.may(meldframe_module::RiskTier::Change));
    assert!(!principal.may(meldframe_module::RiskTier::Delete));
    assert_eq!(w.audited(), [("grant_approved", "approved")]);
}

#[tokio::test]
async fn an_approval_with_no_body_gives_read_only() {
    let w = world().await;
    let pending = w.pending().await;
    let approved = w
        .send(Ask::post(&path(pending.id.as_str(), "approve")).page(ADA_COOKIE))
        .await;
    assert_eq!(approved.status(), 200, "{approved:?}");
    assert_eq!(w.tiers(&approved.json()["grant"]), ["read"]);
    let who = w.call(&w.token()).await.unwrap();
    assert!(!who.principal().may(meldframe_module::RiskTier::Change));
}

#[tokio::test]
async fn a_second_approval_is_refused_and_keeps_the_first_cap() {
    let w = world().await;
    let id = w.pending().await.id;
    let url = path(id.as_str(), "approve");
    let first = json!({"cap": ["read", "change"]}).to_string();
    let wider = json!({"cap": ["read", "change", "delete"]}).to_string();
    let a = w.send(Ask::post(&url).page(ADA_COOKIE).body(&first)).await;
    assert_eq!(a.status(), 200);
    let b = w.send(Ask::post(&url).page(ADA_COOKIE).body(&wider)).await;
    assert_eq!(b.status(), 409, "{b:?}");
    assert_eq!(b.code(), "grant_wrong_state");
    assert_eq!(b.json()["error"]["state"], "active");
    assert_eq!(w.grant(id.as_str()).cap.tiers().len(), 2);
    assert_eq!(w.audited().len(), 1, "a refused decision is not logged");
}

#[tokio::test]
async fn a_denied_grant_stays_denied_and_its_agent_is_refused() {
    let w = world().await;
    let id = w.pending().await.id;
    let denied = w
        .send(Ask::post(&path(id.as_str(), "deny")).page(ADA_COOKIE))
        .await;
    assert_eq!(denied.status(), 200, "{denied:?}");
    no_store(&denied);
    assert_eq!(denied.json()["grant"]["state"], "revoked");
    assert_eq!(w.refused(&w.token()).await, "grant_revoked");

    let approve = w
        .send(Ask::post(&path(id.as_str(), "approve")).page(ADA_COOKIE))
        .await;
    assert_eq!(approve.status(), 409, "{approve:?}");
    assert_eq!(approve.code(), "grant_wrong_state");
    assert_eq!(w.state(id.as_str()).as_str(), "revoked");
    assert_eq!(w.refused(&w.token()).await, "grant_revoked");
    assert_eq!(w.audited(), [("grant_revoked", "denied")]);
    assert_eq!(*w.ended.lock().unwrap(), [id.as_str().to_owned()]);
}

#[tokio::test]
async fn only_a_pending_grant_can_be_denied() {
    let w = world().await;
    let id = w.pending().await.id;
    let ok = w
        .send(Ask::post(&path(id.as_str(), "approve")).page(ADA_COOKIE))
        .await;
    assert_eq!(ok.status(), 200);
    let deny = w
        .send(Ask::post(&path(id.as_str(), "deny")).page(ADA_COOKIE))
        .await;
    assert_eq!(deny.status(), 409, "{deny:?}");
    assert_eq!(deny.code(), "grant_wrong_state");
    assert!(
        w.call(&w.token()).await.is_ok(),
        "the agent keeps its grant"
    );
}

#[tokio::test]
async fn a_revoke_ends_the_grant_its_next_call_and_its_sockets() {
    let w = world().await;
    let id = w.pending().await.id;
    let ok = w
        .send(Ask::post(&path(id.as_str(), "approve")).page(ADA_COOKIE))
        .await;
    assert_eq!(ok.status(), 200);
    let identity = w.call(&w.token()).await.expect("let in");
    let session = identity.session().cloned().expect("bound to its grant");
    assert!(LiveGrants::owns(&session));
    assert!(w.auth.is_current(&session));
    let epoch = w.live.epoch();

    let gone = w
        .send(Ask::delete(&path(id.as_str(), "")).page(ADA_COOKIE))
        .await;
    assert_eq!(gone.status(), 204, "{gone:?}");
    no_store(&gone);
    assert!(gone.text.is_empty());

    assert_eq!(w.refused(&w.token()).await, "grant_revoked");
    assert!(!w.auth.is_current(&session), "its sockets close");
    assert!(w.live.epoch() > epoch, "the bus carried it");
    assert_eq!(*w.ended.lock().unwrap(), [id.as_str().to_owned()]);
    assert_eq!(
        w.audited(),
        [("grant_approved", "approved"), ("grant_revoked", "revoked")]
    );
}

#[tokio::test]
async fn a_second_revoke_is_204_and_writes_nothing_more() {
    let w = world().await;
    let id = w.pending().await.id;
    let url = path(id.as_str(), "");
    let ok = w
        .send(Ask::post(&path(id.as_str(), "approve")).page(ADA_COOKIE))
        .await;
    assert_eq!(ok.status(), 200);
    for _ in 0..3 {
        let gone = w.send(Ask::delete(&url).page(ADA_COOKIE)).await;
        assert_eq!(gone.status(), 204, "{gone:?}");
    }
    assert_eq!(w.audited().len(), 2);
    assert_eq!(w.ended.lock().unwrap().len(), 1);
    assert_eq!(w.refused(&w.token()).await, "grant_revoked");
}

#[tokio::test]
async fn a_pending_grant_is_denied_and_not_revoked() {
    let w = world().await;
    let id = w.pending().await.id;
    let gone = w
        .send(Ask::delete(&path(id.as_str(), "")).page(ADA_COOKIE))
        .await;
    assert_eq!(gone.status(), 409, "{gone:?}");
    assert_eq!(gone.code(), "grant_wrong_state");
    assert_eq!(w.state(id.as_str()).as_str(), "pending");
    assert!(w.audited().is_empty() && w.ended.lock().unwrap().is_empty());
}

#[tokio::test]
async fn allow_again_lets_a_revoked_client_in_with_a_new_grant() {
    let w = world().await;
    let old = w.pending().await;
    let url = path(old.id.as_str(), "allow-again");

    let early = w.send(Ask::post(&url).page(ADA_COOKIE)).await;
    assert_eq!(
        early.status(),
        409,
        "a pending grant is not revoked: {early:?}"
    );
    assert_eq!(early.code(), "grant_wrong_state");

    let deny = w
        .send(Ask::post(&path(old.id.as_str(), "deny")).page(ADA_COOKIE))
        .await;
    assert_eq!(deny.status(), 200);
    let old_token = w.token();
    w.time.advance(5);
    let cap = json!({"cap": ["read", "delete"]}).to_string();
    let again = w.send(Ask::post(&url).page(ADA_COOKIE).body(&cap)).await;
    assert_eq!(again.status(), 200, "{again:?}");
    no_store(&again);
    let grant = again.json()["grant"].clone();
    assert_eq!(grant["state"], "active");
    assert_ne!(grant["id"], old.id.as_str(), "a new grant");
    assert_eq!(grant["label"], old.label.as_str());
    assert_eq!(w.tiers(&grant), ["read", "delete"]);
    assert_eq!(w.state(old.id.as_str()).as_str(), "revoked");

    // A token from before the decision does not act as the new grant: the client comes with a new one.
    assert_eq!(w.refused(&old_token).await, "grant_revoked");
    // Past the leeway the table gives a bound (a minute), a token made now is the new grant's.
    w.time.advance(120);
    let who = w.call(&w.token()).await.expect("let in again");
    assert_eq!(
        who.principal().actor,
        format!("agent:{}", grant["id"].as_str().unwrap())
    );
    assert!(
        w.audited()
            .contains(&("grant_allowed_again", "allowed_again"))
    );

    let twice = w.send(Ask::post(&url).page(ADA_COOKIE)).await;
    assert_eq!(
        twice.status(),
        409,
        "the client is allowed already: {twice:?}"
    );
}

#[tokio::test]
async fn the_list_puts_live_grants_first_then_the_newest_revoked() {
    let w = world().await;
    let first = w.pending().await;
    let gone = w
        .send(Ask::post(&path(first.id.as_str(), "deny")).page(ADA_COOKIE))
        .await;
    assert_eq!(gone.status(), 200);
    w.time.advance(60);
    let second = w.pending_for(OTHER_AGENT, ADA, &w.ada).await;
    let list = w.send(Ask::get("/v1/grants").page(ADA_COOKIE)).await.json();
    let ids: Vec<_> = list["grants"]
        .as_array()
        .unwrap()
        .iter()
        .map(|g| g["id"].as_str().unwrap().to_owned())
        .collect();
    assert_eq!(ids, [second.id.as_str(), first.id.as_str()]);
    assert_eq!(list["grants"][1]["state"], "revoked");
    assert!(list["grants"][1]["revokedAt"].is_number());
}
