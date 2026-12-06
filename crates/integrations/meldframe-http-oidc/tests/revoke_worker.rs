//! The worker that drains the queue of revokes the grant table owes the provider (ADR-0022, slice 16b), over the memory
//! adapter of the identity seam, with a clock the test moves a day at a time. The provider is the fake where an answer
//! matters (a refresh token is really removed) and a counting stub where only the schedule matters.

mod common;

use common::agent::{PERSON, agent_tokens, refresh};
use common::stub::{self, Answer, Stub};
use common::*;
use meldframe_http_oidc::{AuthLog, MemoryLog, OidcClient, PASS_LIMIT, Pass, RevokeWorker};
use meldframe_identity::{
    Grant, GrantId, GrantState, GrantTicket, ID_ENTROPY, IdentityError, IdentityStore, IdpRevoke,
    MemoryIdentity, NewIds, PersonId, SignIn, SignupPolicy, Subject, TierCap, TokenClaim,
    WorkspaceId,
};
use meldframe_identity_pg::{NewEvent, Recorded};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;

const T0: u64 = 1_800_000_000_000;
const SECOND: u64 = 1_000;
const MINUTE_MS: u64 = 60 * SECOND;
const HOUR_MS: u64 = 60 * MINUTE_MS;

struct Rig {
    store: Arc<Mutex<MemoryIdentity>>,
    now: Arc<AtomicU64>,
    log: Arc<MemoryLog>,
    worker: Arc<RevokeWorker<MemoryIdentity>>,
    person: PersonId,
    workspace: WorkspaceId,
    grants: Vec<GrantId>,
}

impl Rig {
    fn at(&self, ms: u64) {
        self.now.store(ms, Ordering::SeqCst);
    }
    fn grant(&self, id: &GrantId) -> Grant {
        self.store.lock().unwrap().grant(id).unwrap().unwrap()
    }
    fn first(&self) -> Grant {
        self.grant(&self.grants[0])
    }
    fn codes(&self) -> Vec<String> {
        self.log
            .events()
            .into_iter()
            .map(|e| e.code)
            .collect::<Vec<_>>()
    }
}

/// A person whose subject is `sub` at `issuer`, with an approved grant for each client, all revoked at `T0` so that a call
/// is owed for each, due at once. The worker reads the clock the rig moves.
fn rig_with(client: OidcClient, issuer: &str, sub: &str, clients: &[&str]) -> Rig {
    let mut memory = MemoryIdentity::new();
    let subject = Subject::new(issuer, sub).unwrap();
    let signed = memory
        .sign_in(SignIn::new(
            subject.clone(),
            "Ada",
            NewIds::from_entropy(&[7; 2 * ID_ENTROPY]),
            SignupPolicy::Open { max_people: 10 },
        ))
        .unwrap();
    let mut grants = Vec::new();
    for (i, name) in clients.iter().enumerate() {
        let ticket = GrantTicket {
            id: GrantId::from_entropy(&[i as u8 + 1; ID_ENTROPY]),
            name: None,
        };
        let claim = TokenClaim {
            subject: subject.clone(),
            client: meldframe_identity::ClientId::new(name).unwrap(),
            iat_ms: T0 - HOUR_MS,
        };
        memory.admit_token(&claim, &ticket, T0 - HOUR_MS).unwrap();
        memory
            .approve_grant(
                &signed.person.id,
                &ticket.id,
                TierCap::read_only(),
                T0 - HOUR_MS,
            )
            .unwrap();
        let revoked = memory
            .revoke_grant(&signed.person.id, &ticket.id, T0)
            .unwrap();
        assert_eq!(revoked.idp_revoke, IdpRevoke::Queued);
        assert_eq!(revoked.next_attempt_ms, Some(T0), "due at once");
        grants.push(ticket.id);
    }
    let store = Arc::new(Mutex::new(memory));
    let now = Arc::new(AtomicU64::new(T0));
    let clock = now.clone();
    let log = Arc::new(MemoryLog::new());
    let worker = RevokeWorker::new(
        store.clone(),
        client,
        Arc::new(move || clock.load(Ordering::SeqCst)),
    )
    .logged(log.clone() as Arc<dyn AuthLog>);
    Rig {
        store,
        now,
        log,
        worker: Arc::new(worker),
        person: signed.person.id,
        workspace: signed.workspace,
        grants,
    }
}

async fn on_fake(clients: &[&str]) -> (Rig, meldframe_fake_idp::FakeIdp) {
    let time = Time::at(NOW);
    let idp = start(&time).await;
    let rig = rig_with(client(idp.issuer(), &time), idp.issuer(), PERSON, clients);
    (rig, idp)
}

/// A stub that counts what it was asked and answers `answer`; the client of it waits 400 ms at most.
async fn counting(answer: impl Fn() -> Answer + Send + Sync + 'static) -> (Stub, Rig) {
    let served = Stub::start(move |_| answer()).await;
    let time = Time::at(NOW);
    let settings = settings_for(&served.issuer)
        .timeout(Duration::from_millis(400))
        .unwrap();
    let rig = rig_with(
        client_with(settings, &time),
        &served.issuer,
        PERSON,
        &[AGENT],
    );
    (served, rig)
}

#[tokio::test]
async fn a_true_confirms_at_the_time_of_the_answer_and_removes_the_refresh_token() {
    let (rig, idp) = on_fake(&[AGENT]).await;
    let tokens = agent_tokens(&idp).await;
    let refresh_token = tokens["refresh_token"].as_str().unwrap().to_owned();
    rig.at(T0 + 7 * SECOND);
    let pass = rig.worker.pass().await;
    assert_eq!(
        pass,
        Pass {
            due: 1,
            confirmed: 1,
            ..Pass::default()
        }
    );
    let grant = rig.first();
    assert_eq!(grant.idp_revoke, IdpRevoke::Confirmed);
    assert_eq!(grant.confirmed_ms, Some(T0 + 7 * SECOND));
    assert_eq!(grant.attempts, 1);
    assert_eq!(grant.state, GrantState::Revoked);
    assert_eq!(refresh(&idp, &refresh_token).await.status, 400);
    assert_eq!(rig.codes(), ["confirmed"]);
    let event = &rig.log.events()[0];
    assert_eq!(event.grant.as_ref(), Some(&rig.grants[0]));
    assert_eq!(event.person.as_ref(), Some(&rig.person));
    assert_eq!(event.workspace.as_ref(), Some(&rig.workspace));
    assert_eq!(event.subject, None, "the log holds no subject");
    assert_eq!(
        rig.worker.pass().await,
        Pass::default(),
        "nothing is owed now"
    );
}

#[tokio::test]
async fn the_schedule_is_5s_30s_5min_30min_then_2h_and_a_day_after_the_revoke_it_gives_up() {
    let (served, rig) = counting(|| stub::json(403, r#"{"error":"access_denied"}"#)).await;
    let waits = [
        5 * SECOND,
        30 * SECOND,
        5 * MINUTE_MS,
        30 * MINUTE_MS,
        2 * HOUR_MS,
    ];
    let mut at = T0;
    let mut attempts = 0usize;
    loop {
        rig.at(at);
        let before = served.count();
        let pass = rig.worker.pass().await;
        attempts += 1;
        assert_eq!(
            served.count(),
            before + 1,
            "one request for each attempt, at {at}"
        );
        let wait = waits[(attempts - 1).min(waits.len() - 1)];
        let grant = rig.first();
        assert_eq!(grant.attempts as usize, attempts);
        if at + wait > T0 + 24 * HOUR_MS {
            assert_eq!(pass.gave_up, 1, "the last attempt is {attempts} at {at}");
            assert_eq!(grant.idp_revoke, IdpRevoke::Failed);
            assert_eq!(grant.next_attempt_ms, None);
            break;
        }
        assert_eq!(pass.retry, 1);
        assert_eq!(grant.idp_revoke, IdpRevoke::Queued);
        assert_eq!(grant.next_attempt_ms, Some(at + wait), "attempt {attempts}");
        // One millisecond early nothing is due and nothing is asked.
        rig.at(at + wait - 1);
        assert_eq!(rig.worker.pass().await, Pass::default());
        assert_eq!(served.count(), before + 1);
        at += wait;
    }
    assert_eq!(
        attempts, 16,
        "four steps, then twelve of 2 h, the last of which gives up"
    );
    assert_eq!(
        rig.first().confirmed_ms,
        None,
        "nothing confirmed, so the deny never lifts by itself"
    );
    let calls = served.count();
    rig.at(T0 + 48 * HOUR_MS);
    assert_eq!(rig.worker.pass().await, Pass::default());
    assert_eq!(
        served.count(),
        calls,
        "a failed call is not made again by the worker"
    );
    let codes = rig.codes();
    assert_eq!(codes.last().map(String::as_str), Some("gave_up"));
    assert_eq!(
        codes.iter().filter(|c| *c == "revoke_forbidden").count(),
        attempts
    );
}

#[tokio::test]
async fn every_answer_that_is_not_true_leaves_the_call_queued_for_the_next_try() {
    let redirect = Stub::start(|_| stub::json(200, "{}")).await;
    let location = redirect.url("/x");
    type Reply = Box<dyn Fn() -> Answer + Send + Sync>;
    let answers: Vec<(&str, Reply)> = vec![
        (
            "revoked_false",
            Box::new(|| stub::json(200, r#"{"revoked":false}"#)),
        ),
        (
            "revoke_forbidden",
            Box::new(|| stub::json(403, r#"{"error":"x"}"#)),
        ),
        (
            "revoke_unauthorized",
            Box::new(|| stub::json(401, r#"{"error":"x"}"#)),
        ),
        (
            "revoke_refused",
            Box::new(|| stub::json(400, r#"{"error":"x"}"#)),
        ),
        (
            "revoke_no_answer",
            Box::new(|| stub::json(200, r#"{"revoked":"yes"}"#)),
        ),
        (
            "provider_server_error",
            Box::new(|| stub::reply(500, &[], b"")),
        ),
        ("provider_server_error", Box::new(|| stub::json(429, "{}"))),
        ("provider_unreachable", Box::new(|| Answer::Close)),
        ("provider_timeout", Box::new(|| Answer::Hang)),
        ("provider_not_json", Box::new(|| stub::json(200, "x"))),
        (
            "provider_redirect",
            Box::new(move || stub::reply(307, &[("Location", &location)], b"")),
        ),
    ];
    for (code, answer) in answers {
        let (_served, rig) = counting(answer).await;
        let pass = rig.worker.pass().await;
        assert_eq!(pass.retry, 1, "{code}");
        assert_eq!(pass.confirmed, 0, "{code}");
        let grant = rig.first();
        assert_eq!(grant.idp_revoke, IdpRevoke::Queued, "{code}");
        assert_eq!(grant.confirmed_ms, None, "{code}");
        assert_eq!(grant.attempts, 1, "{code}");
        assert_eq!(grant.next_attempt_ms, Some(T0 + 5 * SECOND), "{code}");
        assert_eq!(grant.state, GrantState::Revoked, "{code}");
        assert_eq!(rig.codes(), [code]);
    }
    assert_eq!(redirect.count(), 0, "a redirect is followed nowhere");
}

#[tokio::test]
async fn an_answer_that_arrives_after_allow_again_is_dropped_and_confirms_nothing() {
    type Pending = Option<(Arc<Mutex<MemoryIdentity>>, PersonId, GrantId)>;
    let store_slot: Arc<Mutex<Pending>> = Arc::default();
    let slot = store_slot.clone();
    let (_served, rig) = counting(move || {
        // The person presses Allow again while the call is in flight, then the provider answers true.
        if let Some((store, person, id)) = slot.lock().unwrap().take() {
            let ticket = GrantTicket {
                id: GrantId::from_entropy(&[99; ID_ENTROPY]),
                name: None,
            };
            store
                .lock()
                .unwrap()
                .allow_again(&person, &id, TierCap::read_only(), &ticket, T0 + 1)
                .unwrap();
        }
        stub::json(200, r#"{"revoked":true}"#)
    })
    .await;
    *store_slot.lock().unwrap() =
        Some((rig.store.clone(), rig.person.clone(), rig.grants[0].clone()));
    rig.at(T0 + 2);
    let pass = rig.worker.pass().await;
    assert_eq!(
        pass,
        Pass {
            due: 1,
            dropped: 1,
            ..Pass::default()
        }
    );
    let old = rig.first();
    assert_eq!(old.idp_revoke, IdpRevoke::Cancelled);
    assert_eq!(
        old.confirmed_ms, None,
        "a confirmation of the old grant is not the new grant's"
    );
    assert_eq!(rig.codes(), ["answer_dropped"]);
    assert_eq!(rig.worker.pass().await, Pass::default());
}

#[tokio::test]
async fn a_person_from_another_issuer_is_not_asked_about_at_this_one() {
    let served = Stub::start(|_| stub::json(200, r#"{"revoked":true}"#)).await;
    let time = Time::at(NOW);
    let rig = rig_with(
        client(&served.issuer, &time),
        "http://127.0.0.1:1",
        PERSON,
        &[AGENT],
    );
    let pass = rig.worker.pass().await;
    assert_eq!(pass.retry, 1);
    assert_eq!(
        served.count(),
        0,
        "no call: the subject means nothing at this provider"
    );
    assert_eq!(rig.first().idp_revoke, IdpRevoke::Queued);
    assert_eq!(rig.codes(), ["other_issuer"]);
}

#[tokio::test]
async fn a_pass_makes_at_most_eight_calls_and_the_next_one_takes_the_rest() {
    let served = Stub::start(|_| stub::json(200, r#"{"revoked":true}"#)).await;
    let time = Time::at(NOW);
    let names: Vec<String> = (0..10).map(|i| format!("client_{i}")).collect();
    let refs: Vec<&str> = names.iter().map(String::as_str).collect();
    let rig = rig_with(client(&served.issuer, &time), &served.issuer, PERSON, &refs);
    assert_eq!(PASS_LIMIT, 8);
    let first = rig.worker.pass().await;
    assert_eq!((first.due, first.confirmed), (8, 8));
    assert_eq!(served.count(), 8);
    let second = rig.worker.pass().await;
    assert_eq!((second.due, second.confirmed), (2, 2));
    assert_eq!(rig.worker.pass().await, Pass::default());
    let confirmed = rig
        .grants
        .iter()
        .filter(|id| rig.grant(id).idp_revoke == IdpRevoke::Confirmed)
        .count();
    assert_eq!(confirmed, 10);
}

#[tokio::test]
async fn a_woken_worker_passes_at_once_and_a_sleeping_one_waits_for_its_tick() {
    let (rig, idp) = on_fake(&[AGENT]).await;
    let _tokens = agent_tokens(&idp).await;
    // The call is due at T0 and the clock is a millisecond short of it: the first pass finds nothing, and the next tick is
    // an hour away.
    rig.at(T0 - 1);
    let worker = rig.worker.clone();
    let run = tokio::spawn(async move { worker.run(Duration::from_secs(3600)).await });
    tokio::time::sleep(Duration::from_millis(300)).await;
    rig.at(T0);
    tokio::time::sleep(Duration::from_millis(400)).await;
    assert_eq!(rig.first().attempts, 0, "asleep until its tick or a wake");
    (rig.worker.waker())();
    let mut confirmed = false;
    for _ in 0..100 {
        if rig.first().idp_revoke == IdpRevoke::Confirmed {
            confirmed = true;
            break;
        }
        tokio::time::sleep(Duration::from_millis(50)).await;
    }
    run.abort();
    assert!(confirmed, "a wake makes the pass");
}

/// A store whose mutex a panic poisoned cannot answer: the pass says so and the worker goes on.
#[tokio::test]
async fn a_store_that_cannot_answer_ends_the_pass_without_a_panic_or_a_call() {
    let served = Stub::start(|_| stub::json(200, r#"{"revoked":true}"#)).await;
    let time = Time::at(NOW);
    let rig = rig_with(
        client(&served.issuer, &time),
        &served.issuer,
        PERSON,
        &[AGENT],
    );
    let store = rig.store.clone();
    let _ = std::thread::spawn(move || {
        let _held = store.lock().unwrap();
        panic!("a writer died holding the store");
    })
    .join();
    let pass = rig.worker.pass().await;
    assert!(pass.store_unavailable);
    assert_eq!(pass.due, 0);
    assert_eq!(served.count(), 0);
    assert!(rig.store.lock().is_err());
}

struct Broken;

impl AuthLog for Broken {
    fn record(&self, _: &NewEvent, _: u64) -> Result<Recorded, IdentityError> {
        Err(IdentityError::Unavailable)
    }
}

#[tokio::test]
async fn a_log_that_cannot_be_written_loses_nothing_the_table_holds() {
    let served = Stub::start(|_| stub::json(200, r#"{"revoked":true}"#)).await;
    let time = Time::at(NOW);
    let rig = rig_with(
        client(&served.issuer, &time),
        &served.issuer,
        PERSON,
        &[AGENT],
    );
    let worker = RevokeWorker::new(
        rig.store.clone(),
        client(&served.issuer, &time),
        Arc::new(|| T0),
    )
    .logged(Arc::new(Broken));
    let pass = worker.pass().await;
    assert_eq!(pass.confirmed, 1);
    assert_eq!(rig.first().idp_revoke, IdpRevoke::Confirmed);
}

#[tokio::test]
async fn the_worker_prints_nothing_of_what_it_holds() {
    let (rig, _idp) = on_fake(&[AGENT]).await;
    let shown = format!("{:?}", rig.worker);
    assert_eq!(shown, "RevokeWorker { .. }");
    for word in [PERSON, AGENT, SECRET] {
        assert!(!shown.contains(word));
    }
    // Every code the log got is one of ours: lower case words, never text from outside.
    let _ = rig.worker.pass().await;
    for code in rig.codes() {
        assert!(
            code.bytes().all(|b| b.is_ascii_lowercase() || b == b'_'),
            "{code}"
        );
    }
}
