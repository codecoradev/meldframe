//! The revoke at the identity provider, from the person's click to the provider's refresh grant (ADR-0022, slice 16b): the
//! grant is revoked here at once, and the deny stays until the provider says `revoked: true` or the person allows the
//! client again. Real routes, the real worker and client, the fake provider with its failure switches, one clock.

mod common;

use common::agent::{agent_tokens, refresh};
use common::*;
use meldframe_fake_idp::Fault;
use meldframe_identity::{GrantId, IdpRevoke};
use serde_json::json;
use std::sync::atomic::Ordering;

/// A grant the person approved, a refresh token of the agent at the provider, and the person's revoke: the grant, the
/// token of the agent from before, and the refresh token.
async fn revoked(w: &World) -> (GrantId, String, String) {
    let id = w.pending().await.id;
    let ok = w
        .send(Ask::post(&path(id.as_str(), "approve")).page(ADA_COOKIE))
        .await;
    assert_eq!(ok.status(), 200, "{ok:?}");
    let tokens = agent_tokens(&w.idp).await;
    let refresh_token = tokens["refresh_token"].as_str().expect("a refresh token");
    let before = w.token();
    assert!(w.call(&before).await.is_ok(), "let in while active");
    let gone = w
        .send(Ask::delete(&path(id.as_str(), "")).page(ADA_COOKIE))
        .await;
    assert_eq!(gone.status(), 204, "{gone:?}");
    (id, before, refresh_token.to_owned())
}

fn idp_state(w: &World, id: &GrantId) -> (IdpRevoke, u32, Option<u64>, Option<u64>) {
    let g = w.grant(id.as_str());
    (g.idp_revoke, g.attempts, g.next_attempt_ms, g.confirmed_ms)
}

/// The refresh grant at the provider, answered with a new access token (or the refusal's status).
async fn refreshed(w: &World, token: &str) -> (u16, Option<String>) {
    let reply = refresh(&w.idp, token).await;
    let access =
        (reply.status == 200).then(|| reply.json()["access_token"].as_str().unwrap().to_owned());
    (reply.status, access)
}

#[tokio::test]
async fn a_revoke_is_local_at_once_and_a_true_answer_removes_the_refresh_token_and_lifts_the_deny()
{
    let w = world().await;
    let (id, before, refresh_token) = revoked(&w).await;

    // Before the worker has made any call: revoked here, the call is queued and the worker was woken.
    assert_eq!(w.state(id.as_str()).as_str(), "revoked");
    assert_eq!(w.refused(&before).await, "grant_revoked");
    assert_eq!(
        idp_state(&w, &id),
        (IdpRevoke::Queued, 0, Some(w.time.ms()), None)
    );
    assert_eq!(w.wakes.load(Ordering::SeqCst), 1);

    let pass = w.worker.pass().await;
    assert_eq!((pass.due, pass.confirmed, pass.retry), (1, 1, 0));
    let (state, attempts, next, confirmed) = idp_state(&w, &id);
    assert_eq!((state, attempts, next), (IdpRevoke::Confirmed, 1, None));
    assert_eq!(confirmed, Some(w.time.ms()));
    assert_eq!(
        w.state(id.as_str()).as_str(),
        "revoked",
        "confirmed changes the bound and not the state"
    );

    // The provider took the refresh token away.
    assert_eq!(refreshed(&w, &refresh_token).await.0, 400);
    // A token from before still never acts; one minted past the leeway is a new consent and the person is asked.
    assert_eq!(w.refused(&before).await, "grant_revoked");
    w.time.advance(120);
    assert_eq!(w.refused(&w.token()).await, "grant_pending");
    let list = w.send(Ask::get("/v1/grants").page(ADA_COOKIE)).await.json();
    assert_eq!(list["grants"][0]["state"], "pending");
    assert_eq!(list["grants"][1]["idpRevoke"], "confirmed");
    assert_eq!(list["grants"][1]["confirmedAt"], json!(confirmed));
    assert_eq!(list["grants"][1]["idpAttempts"], 1);
}

#[tokio::test]
async fn a_false_answer_keeps_the_deny_and_a_token_the_provider_still_refreshes_is_refused() {
    let w = world().await;
    let (id, before, refresh_token) = revoked(&w).await;
    w.idp.control().set(Fault::RevokeFalse, true);
    let pass = w.worker.pass().await;
    assert_eq!((pass.due, pass.confirmed, pass.retry), (1, 0, 1));
    assert_eq!(
        idp_state(&w, &id),
        (IdpRevoke::Queued, 1, Some(w.time.ms() + 5_000), None)
    );

    // The provider has not removed it: the agent refreshes and gets a token with a later `iat`, and Meldframe refuses it.
    w.time.advance(120);
    let (status, access) = refreshed(&w, &refresh_token).await;
    assert_eq!(status, 200);
    assert_eq!(w.refused(&access.unwrap()).await, "grant_revoked");
    assert_eq!(w.refused(&before).await, "grant_revoked");
    assert_eq!(w.refused(&w.token()).await, "grant_revoked");
    assert_eq!(w.state(id.as_str()).as_str(), "revoked");

    // The provider comes round: the next call confirms, and the refresh token is gone.
    w.idp.control().set(Fault::RevokeFalse, false);
    let pass = w.worker.pass().await;
    assert_eq!((pass.due, pass.confirmed), (1, 1));
    assert_eq!(idp_state(&w, &id).0, IdpRevoke::Confirmed);
    assert_eq!(refreshed(&w, &refresh_token).await.0, 400);
}

#[tokio::test]
async fn a_refusal_or_an_outage_keeps_the_deny_and_queues_the_next_call() {
    for fault in [Fault::RevokeRefused, Fault::Down, Fault::Empty500] {
        let w = world().await;
        let (id, before, _) = revoked(&w).await;
        w.idp.control().set(fault, true);
        let pass = w.worker.pass().await;
        assert_eq!(
            (pass.due, pass.confirmed, pass.retry),
            (1, 0, 1),
            "{fault:?}"
        );
        let at = w.time.ms();
        assert_eq!(
            idp_state(&w, &id),
            (IdpRevoke::Queued, 1, Some(at + 5_000), None),
            "{fault:?}"
        );
        w.time.advance(120);
        assert_eq!(w.refused(&before).await, "grant_revoked", "{fault:?}");
        assert_eq!(
            w.refused(&w.token()).await,
            "grant_revoked",
            "{fault:?}: no new consent while it is open"
        );
        assert_eq!(w.state(id.as_str()).as_str(), "revoked", "{fault:?}");
        // Nothing the provider said, a code, a subject or a secret is on the screen's view of the grant.
        let text = w.send(Ask::get("/v1/grants").page(ADA_COOKIE)).await.text;
        for secret in ["a-secret-of-the-test-web-client", ADA, "revoke_"] {
            assert!(!text.contains(secret), "{fault:?}: {secret} in {text}");
        }
    }
}

#[tokio::test]
async fn allow_again_cancels_the_queued_call_and_the_late_revoke_is_never_made() {
    let w = world().await;
    let (id, before, refresh_token) = revoked(&w).await;
    w.idp.control().set(Fault::Down, true);
    assert_eq!(w.worker.pass().await.retry, 1);
    assert_eq!(idp_state(&w, &id).0, IdpRevoke::Queued);

    w.time.advance(10);
    let again = w
        .send(Ask::post(&path(id.as_str(), "allow-again")).page(ADA_COOKIE))
        .await;
    assert_eq!(again.status(), 200, "{again:?}");
    let new_id = again.json()["grant"]["id"].as_str().unwrap().to_owned();
    assert_ne!(new_id, id.as_str());
    assert_eq!(idp_state(&w, &id), (IdpRevoke::Cancelled, 1, None, None));

    // The provider is back, and nothing is owed: the pass makes no call, so the new grant's refresh tokens stand.
    w.idp.control().set(Fault::Down, false);
    w.time.advance(3_600);
    let pass = w.worker.pass().await;
    assert_eq!((pass.due, pass.confirmed, pass.retry), (0, 0, 0));
    let (status, access) = refreshed(&w, &refresh_token).await;
    assert_eq!(status, 200, "the refresh token was not revoked");
    // The agent that refreshes is the new grant's: a token from before the decision is refused, a later one acts.
    assert_eq!(w.refused(&before).await, "grant_revoked");
    let who = w.call(&access.unwrap()).await.expect("the new grant");
    assert_eq!(who.principal().actor, format!("agent:{new_id}"));
    assert_eq!(w.state(&new_id).as_str(), "active");
    assert_eq!(w.state(id.as_str()).as_str(), "revoked");
}

#[tokio::test]
async fn a_retry_is_due_now_wakes_the_worker_and_confirms_without_waiting_for_the_backoff() {
    let w = world().await;
    let (id, _, refresh_token) = revoked(&w).await;
    w.idp.control().set(Fault::Down, true);
    assert_eq!(w.worker.pass().await.retry, 1);
    let woke = w.wakes.load(Ordering::SeqCst);
    assert!(
        idp_state(&w, &id).2.unwrap() > w.time.ms(),
        "the next call is five seconds away"
    );

    let url = path(id.as_str(), "retry-revoke");
    let retry = w.send(Ask::post(&url).page(ADA_COOKIE)).await;
    assert_eq!(retry.status(), 200, "{retry:?}");
    let grant = retry.json()["grant"].clone();
    assert_eq!(grant["state"], "revoked");
    assert_eq!(grant["idpRevoke"], "queued");
    assert_eq!(grant["idpAttempts"], 0);
    assert_eq!(grant["idpNextAttemptAt"], w.time.ms());
    assert_eq!(w.wakes.load(Ordering::SeqCst), woke + 1);
    assert!(w.audited().contains(&("idp_revoke", "retry_requested")));

    // The same clock, the provider back: the one pass makes the call that was forced.
    w.idp.control().set(Fault::Down, false);
    let pass = w.worker.pass().await;
    assert_eq!((pass.due, pass.confirmed), (1, 1));
    assert_eq!(idp_state(&w, &id).0, IdpRevoke::Confirmed);
    assert_eq!(refreshed(&w, &refresh_token).await.0, 400);

    // A second retry is refused: the call is confirmed.
    let again = w.send(Ask::post(&url).page(ADA_COOKIE)).await;
    assert_eq!(again.status(), 409, "{again:?}");
    assert_eq!(again.code(), "revoke_not_retryable");
    assert_eq!(again.json()["error"]["state"], "confirmed");
}

#[tokio::test]
async fn a_call_that_gave_up_is_tried_again_by_the_person_with_the_count_started_over() {
    let w = world().await;
    let (id, _, _) = revoked(&w).await;
    // A refusal leaves the key set alone (a key set is served stale for a day when the provider is down, and this runs
    // for longer than that).
    w.idp.control().set(Fault::RevokeRefused, true);
    let mut passes = 0;
    while idp_state(&w, &id).0 == IdpRevoke::Queued {
        // Half an hour at a time, and the person is at the page: a session that is not used for long ends.
        w.time.advance(1_800);
        let page = w.send(Ask::get("/v1/grants").page(ADA_COOKIE)).await;
        assert_eq!(page.status(), 200, "{page:?}");
        w.worker.pass().await;
        passes += 1;
        assert!(passes < 100, "it must give up after a day");
    }
    let (state, attempts, next, _) = idp_state(&w, &id);
    assert_eq!((state, next), (IdpRevoke::Failed, None));
    assert!(attempts > 4, "{attempts}");
    assert_eq!(
        w.refused(&w.token()).await,
        "grant_revoked",
        "a failed call keeps the deny"
    );
    assert_eq!(
        w.worker.pass().await.due,
        0,
        "nothing more is tried by itself"
    );

    let retry = w
        .send(Ask::post(&path(id.as_str(), "retry-revoke")).page(ADA_COOKIE))
        .await;
    assert_eq!(retry.status(), 200, "{retry:?}");
    assert_eq!(
        idp_state(&w, &id),
        (IdpRevoke::Queued, 0, Some(w.time.ms()), None)
    );
    w.idp.control().set(Fault::RevokeRefused, false);
    assert_eq!(w.worker.pass().await.confirmed, 1);
    assert_eq!(idp_state(&w, &id).0, IdpRevoke::Confirmed);
}

/// A retry of grant `id` is refused with `code` and the call's `state`, and it writes nothing and wakes nobody.
async fn retry_refused(w: &World, id: &str, code: &str, state: &str) {
    let audited = w.audited().len();
    let wakes = w.wakes.load(Ordering::SeqCst);
    let before = w.grant(id);
    let a = w
        .send(Ask::post(&path(id, "retry-revoke")).page(ADA_COOKIE))
        .await;
    assert_eq!(a.status(), 409, "{state}: {a:?}");
    assert_eq!(a.code(), code, "{state}");
    assert_eq!(a.json()["error"]["state"], state);
    assert_eq!(a.json()["error"]["retryable"], false);
    assert_eq!(
        w.audited().len(),
        audited,
        "{state}: a refusal writes nothing"
    );
    assert_eq!(
        w.wakes.load(Ordering::SeqCst),
        wakes,
        "{state}: and wakes nobody"
    );
    assert_eq!(w.grant(id), before, "{state}: and changes nothing");
}

#[tokio::test]
async fn a_retry_is_refused_unless_a_call_is_owed() {
    // Confirmed.
    let w = world().await;
    let (id, _, _) = revoked(&w).await;
    w.worker.pass().await;
    retry_refused(&w, id.as_str(), "revoke_not_retryable", "confirmed").await;

    // Cancelled by Allow again.
    let w = world().await;
    let (id, _, _) = revoked(&w).await;
    w.idp.control().set(Fault::Down, true);
    let again = w
        .send(Ask::post(&path(id.as_str(), "allow-again")).page(ADA_COOKIE))
        .await;
    assert_eq!(again.status(), 200, "{again:?}");
    retry_refused(&w, id.as_str(), "revoke_not_retryable", "cancelled").await;
    // The grant it made is active, and a retry of that is a wrong state.
    let active = again.json()["grant"]["id"].as_str().unwrap().to_owned();
    retry_refused(&w, &active, "grant_wrong_state", "active").await;

    // Never owed: a pending grant the person denied.
    let w = world().await;
    let id = w.pending().await.id;
    let deny = w
        .send(Ask::post(&path(id.as_str(), "deny")).page(ADA_COOKIE))
        .await;
    assert_eq!(deny.status(), 200, "{deny:?}");
    retry_refused(&w, id.as_str(), "revoke_not_retryable", "none").await;
}

#[tokio::test]
async fn a_double_retry_is_one_queued_call_and_a_retry_of_a_queued_call_is_allowed() {
    let w = world().await;
    let (id, _, _) = revoked(&w).await;
    w.idp.control().set(Fault::Down, true);
    let url = path(id.as_str(), "retry-revoke");
    for _ in 0..3 {
        let a = w.send(Ask::post(&url).page(ADA_COOKIE)).await;
        assert_eq!(a.status(), 200, "{a:?}");
        assert_eq!(a.json()["grant"]["idpAttempts"], 0);
    }
    let pass = w.worker.pass().await;
    assert_eq!(pass.due, 1, "one call, however many times it was asked for");
    assert_eq!(idp_state(&w, &id).1, 1);
}

#[tokio::test]
async fn a_retry_takes_no_body_and_is_the_pages_and_the_persons_alone() {
    let w = world().await;
    let (id, _, _) = revoked(&w).await;
    w.idp.control().set(Fault::Down, true);
    let url = path(id.as_str(), "retry-revoke");
    for body in [r#"{"cap":["read"]}"#, "[]", "x"] {
        let a = w.send(Ask::post(&url).page(ADA_COOKIE).body(body)).await;
        assert_eq!(a.status(), 400, "{body}: {a:?}");
    }
    // Bob, another workspace: the same words as a grant that does not exist.
    let bob = w.send(Ask::post(&url).page(BOB_COOKIE)).await;
    assert_eq!(
        (bob.status(), bob.code().as_str()),
        (404, "grant_not_found")
    );
    // An agent with a person's name is refused by its kind, and the agent whose grant this is by its own revoked grant:
    // it cannot ask for another call for itself.
    for (token, code) in [
        (IMPOSTOR.to_owned(), "person_required"),
        (w.token(), "grant_revoked"),
    ] {
        let a = w.send(Ask::post(&url).bearer(&token)).await;
        assert_eq!((a.status(), a.code().as_str()), (403, code));
    }
    // A page that is not the server's.
    let evil = w
        .send(
            Ask::post(&url)
                .header("cookie", ADA_COOKIE)
                .header("origin", "https://evil.example"),
        )
        .await;
    assert_eq!(evil.code(), "origin_not_allowed");
    assert_eq!(idp_state(&w, &id).1, 0, "nothing was forced");
    assert!(!w.audited().contains(&("idp_revoke", "retry_requested")));
}

#[tokio::test]
async fn the_worker_writes_the_auth_log_without_a_word_of_the_provider_a_subject_or_a_secret() {
    let w = world().await;
    let (id, _, refresh_token) = revoked(&w).await;
    w.idp.control().set(Fault::RevokeRefused, true);
    w.worker.pass().await;
    w.idp.control().set(Fault::RevokeRefused, false);
    w.time.advance(5);
    w.worker.pass().await;
    let events = w.log.events();
    assert!(events.len() >= 2, "{events:?}");
    let text = format!("{events:?} {:?}", w.worker);
    for secret in [
        "a-secret-of-the-test-web-client",
        refresh_token.as_str(),
        ADA,
        w.token().as_str(),
    ] {
        assert!(!text.contains(secret), "{secret} in {text}");
    }
    assert_eq!(idp_state(&w, &id).0, IdpRevoke::Confirmed);
}

#[tokio::test]
async fn a_revoke_that_was_already_revoked_wakes_nobody_and_queues_nothing_more() {
    let w = world().await;
    let (id, _, _) = revoked(&w).await;
    w.idp.control().set(Fault::Down, true);
    assert_eq!(w.wakes.load(Ordering::SeqCst), 1);
    for _ in 0..3 {
        let gone = w
            .send(Ask::delete(&path(id.as_str(), "")).page(ADA_COOKIE))
            .await;
        assert_eq!(gone.status(), 204);
    }
    assert_eq!(w.wakes.load(Ordering::SeqCst), 1);
    assert_eq!(w.worker.pass().await.due, 1);
}
