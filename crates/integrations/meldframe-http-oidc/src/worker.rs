//! The worker that carries out the revokes the grant table owes the identity provider (ADR-0022, slice 16b).
//!
//! A person's revoke queues one call for the grant, due at once, and the worker drains the queue: it asks the store for the
//! calls that are due, makes each one with [`OidcClient::revoke_grant`] and records the answer. The store decides what an
//! answer comes to (the pure rules of `meldframe-identity`): `revoked: true` confirms and sets `confirmed_ms`, which is the
//! only answer that lifts the deny; `revoked: false`, a refusal and an outage all count an attempt and schedule the next
//! one after 5 s, 30 s, 5 min, 30 min and then every 2 h, and a day after the revoke the grant is `failed`. The worker
//! holds no schedule of its own, so a restart loses nothing: the queue is the table. A call whose grant was cancelled while
//! it was in flight (the person allowed the client again) has its answer dropped by the store.
//!
//! The store is behind a mutex that is held for a store call only, never across the call to the provider, and the store is
//! reached on the blocking pool (the Postgres adapter runs a runtime of its own). Time is the injected wall clock, so a
//! test moves a day in one step. Nothing is printed: a call is written to the auth log as `idp_revoke` with a code, and the
//! log holds ids and fixed words, never a token, a subject, a client id or a word of the provider.

use crate::client::OidcClient;
use crate::signin::AuthLog;
use meldframe_auth::WallClock;
use meldframe_identity::{Grant, IdentityError, IdentityStore, IdpRevoke, RevokeAnswer, RevokeJob};
use meldframe_identity_pg::{EventKind, NewEvent};
use std::sync::{Arc, Mutex};
use std::time::Duration;
use tokio::sync::Notify;

/// The most calls one pass makes. A pass that fills this is followed by another at once.
pub const PASS_LIMIT: usize = 8;

/// How long [`RevokeWorker::run`] sleeps between passes when nothing wakes it: the first retry is 5 s away, so a second
/// is fine-grained enough.
pub const DEFAULT_POLL: Duration = Duration::from_secs(1);

/// What one pass did.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Pass {
    /// The calls that were due.
    pub due: usize,
    /// Calls the provider answered `revoked: true` to, and the store recorded as confirmed.
    pub confirmed: usize,
    /// Calls that did not confirm and are scheduled again.
    pub retry: usize,
    /// Calls that did not confirm and were the last: the grant is `failed` a day after its revoke.
    pub gave_up: usize,
    /// Calls whose answer the store dropped, because the grant was no longer owed one.
    pub dropped: usize,
    /// The store could not be read or written: nothing more was tried in this pass.
    pub store_unavailable: bool,
}

/// The worker. Share it in an `Arc`; [`RevokeWorker::spawn`] runs it.
pub struct RevokeWorker<S> {
    store: Arc<Mutex<S>>,
    client: OidcClient,
    clock: WallClock,
    log: Option<Arc<dyn AuthLog>>,
    wake: Arc<Notify>,
}

impl<S> std::fmt::Debug for RevokeWorker<S> {
    /// Nothing of the client, the store or the queue: a call holds a subject and a client id.
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("RevokeWorker").finish_non_exhaustive()
    }
}

/// What a call came to, in the words of the auth log.
struct Called {
    answer: RevokeAnswer,
    code: &'static str,
}

impl<S: IdentityStore + Send + 'static> RevokeWorker<S> {
    /// A worker over the grant table `store` (the one the bearer resolver and the grants routes read), calling the
    /// provider with `client` and reading the time from `clock` (milliseconds).
    pub fn new(store: Arc<Mutex<S>>, client: OidcClient, clock: WallClock) -> Self {
        RevokeWorker {
            store,
            client,
            clock,
            log: None,
            wake: Arc::new(Notify::new()),
        }
    }

    /// The same, writing each call to `log` as an `idp_revoke` event.
    pub fn logged(mut self, log: Arc<dyn AuthLog>) -> Self {
        self.log = Some(log);
        self
    }

    /// A function that makes [`RevokeWorker::run`] pass now instead of at its next tick: the grants routes call it after a
    /// revoke or a retry they queued, so a person does not wait for the poll.
    pub fn waker(&self) -> Arc<dyn Fn() + Send + Sync> {
        let wake = self.wake.clone();
        Arc::new(move || wake.notify_one())
    }

    /// Passes until the task ends, every `poll` or when woken. Spawn it once for the process.
    pub async fn run(&self, poll: Duration) {
        loop {
            let pass = self.pass().await;
            if pass.due >= PASS_LIMIT && !pass.store_unavailable {
                tokio::task::yield_now().await;
                continue;
            }
            // A wake or the tick, whichever comes first.
            let _ = tokio::time::timeout(poll, self.wake.notified()).await;
        }
    }

    /// [`RevokeWorker::run`] on the runtime, with the default poll.
    pub fn spawn(self: Arc<Self>) -> tokio::task::JoinHandle<()>
    where
        S: Sync,
    {
        tokio::spawn(async move { self.run(DEFAULT_POLL).await })
    }

    /// Makes every call that is due now, at most [`PASS_LIMIT`], one after another, and records each answer.
    pub async fn pass(&self) -> Pass {
        let mut pass = Pass::default();
        let now = (self.clock)();
        let Ok(jobs) = self
            .with_store(move |s| s.due_revokes(now, PASS_LIMIT))
            .await
        else {
            pass.store_unavailable = true;
            return pass;
        };
        pass.due = jobs.len();
        for job in jobs {
            let called = self.call(&job).await;
            // The time of the answer: a confirmation is the moment the refresh tokens were gone, and the next attempt is
            // counted from here.
            let at = (self.clock)();
            let (id, answer) = (job.grant.clone(), called.answer);
            let Ok(grant) = self
                .with_store(move |s| s.record_revoke(&id, answer, at))
                .await
            else {
                pass.store_unavailable = true;
                return pass;
            };
            self.tell(&grant, &called, at, &mut pass).await;
        }
        pass
    }

    /// One call to the provider for `job`, as the words the store and the log take. Never more than one request.
    async fn call(&self, job: &RevokeJob) -> Called {
        // The subject is the provider's of the configured issuer. A grant of a person from another issuer (the
        // configuration changed) is not asked about at this one: another provider's `sub` means nothing here.
        if job.subject.issuer() != self.client.settings().issuer() {
            return Called {
                answer: RevokeAnswer::NotConfirmed,
                code: "other_issuer",
            };
        }
        match self
            .client
            .revoke_grant(job.subject.subject(), job.client.as_str())
            .await
        {
            Ok(true) => Called {
                answer: RevokeAnswer::Confirmed,
                code: "confirmed",
            },
            Ok(false) => Called {
                answer: RevokeAnswer::NotConfirmed,
                code: "revoked_false",
            },
            Err(error) => Called {
                answer: RevokeAnswer::NotConfirmed,
                code: error.code(),
            },
        }
    }

    /// Counts what the store made of the answer, and writes it to the log.
    async fn tell(&self, grant: &Grant, called: &Called, at: u64, pass: &mut Pass) {
        let mut codes = vec![called.code];
        match (grant.idp_revoke, called.answer) {
            (IdpRevoke::Confirmed, RevokeAnswer::Confirmed) => pass.confirmed += 1,
            (IdpRevoke::Queued, RevokeAnswer::NotConfirmed) => pass.retry += 1,
            (IdpRevoke::Failed, RevokeAnswer::NotConfirmed) => {
                pass.gave_up += 1;
                codes.push("gave_up");
            }
            _ => {
                pass.dropped += 1;
                codes = vec!["answer_dropped"];
            }
        }
        let Some(log) = self.log.clone() else {
            return;
        };
        let events: Vec<NewEvent> = codes
            .into_iter()
            .filter_map(|code| NewEvent::new(EventKind::IdpRevoke, code))
            .map(|e| {
                e.of_person(&grant.person)
                    .in_workspace(&grant.workspace)
                    .about_grant(&grant.id)
            })
            .collect();
        // A log that cannot be written is not a reason to lose the answer, which is in the table already.
        let _ = tokio::task::spawn_blocking(move || {
            for event in &events {
                let _ = log.record(event, at);
            }
        })
        .await;
    }

    /// Runs `job` on the store under its lock, on the blocking pool. A lock a panic poisoned, and a pool that cannot run
    /// the job, are a store that cannot answer.
    async fn with_store<T: Send + 'static>(
        &self,
        job: impl FnOnce(&mut S) -> Result<T, IdentityError> + Send + 'static,
    ) -> Result<T, IdentityError> {
        let store = self.store.clone();
        tokio::task::spawn_blocking(move || {
            let mut store = store.lock().map_err(|_| IdentityError::Unavailable)?;
            job(&mut store)
        })
        .await
        .unwrap_or(Err(IdentityError::Unavailable))
    }
}
