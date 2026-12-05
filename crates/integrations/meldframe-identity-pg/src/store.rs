//! The identity store on Postgres and the calls beside the seam: the auth log, the `jti` set and the hourly job.

use std::future::Future;

use meldframe_auth::SessionLimits;
use meldframe_identity::{IdentityError, PersonId, Subject};
use meldframe_store_pg::PgStore;
use sqlx::PgPool;

use crate::db;
use crate::events::{AuthEvent, NewEvent, Recorded, Refused};
use crate::janitor::Cleaned;

/// The identity store on Postgres. Cloning is cheap and shares the pool, as it does for `PgStore`: give each thread
/// its own clone (a write takes `&mut self`, as the seam says; the database is what serialises them).
#[derive(Debug, Clone)]
pub struct PgIdentity {
    store: PgStore,
}

impl PgIdentity {
    /// The identity store of a connected `PgStore`; the migrator has applied the tables when it connected.
    pub fn new(store: PgStore) -> Self {
        PgIdentity { store }
    }

    /// The store whose pool and runtime this adapter uses.
    pub fn store(&self) -> &PgStore {
        &self.store
    }

    pub(crate) fn pool(&self) -> &PgPool {
        self.store.pool()
    }

    pub(crate) async fn begin(&self) -> Result<db::Tx<'_>, IdentityError> {
        self.pool().begin().await.map_err(db::unavailable)
    }

    /// Run a future of this adapter to the end on the store's runtime.
    pub(crate) fn run<F: Future>(&self, future: F) -> F::Output {
        self.store.block_on(future)
    }

    /// Write one event of the auth log at `now_ms`. A refused sign-in is one row for each subject for each day and at
    /// most [`crate::MAX_REFUSED_PER_DAY`] a day, and says which it was.
    pub fn record_event(&self, event: &NewEvent, now_ms: u64) -> Result<Recorded, IdentityError> {
        self.run(self.record_event_async(event, now_ms))
    }

    /// The events about a person, oldest first, at most `limit`.
    pub fn events_of(
        &self,
        person: &PersonId,
        limit: usize,
    ) -> Result<Vec<AuthEvent>, IdentityError> {
        self.run(self.events_of_async(person, limit))
    }

    /// The subjects that were refused sign-up, the latest first, at most `limit`: what the owner reads to allow one.
    pub fn refused(&self, limit: usize) -> Result<Vec<Refused>, IdentityError> {
        self.run(self.refused_async(limit))
    }

    /// Erase a subject from the log: the one update the table allows. The number of rows it was removed from.
    pub fn forget_subject(&self, subject: &Subject) -> Result<u64, IdentityError> {
        self.run(self.forget_subject_async(subject))
    }

    /// Delete the auth events older than [`crate::EVENT_RETENTION_MS`] and nothing younger. The number removed.
    pub fn purge_events(&self, now_ms: u64) -> Result<u64, IdentityError> {
        self.run(self.purge_events_async(now_ms))
    }

    /// Take the `jti` of a logout token for `issuer` until `until_ms`: true for the first taker, false for a second
    /// while the first could still be read (the set a back-channel logout checks, shared by more than one process).
    pub fn remember_jti(
        &self,
        issuer: &str,
        jti: &str,
        until_ms: u64,
        now_ms: u64,
    ) -> Result<bool, IdentityError> {
        self.run(self.remember_jti_async(issuer, jti, until_ms, now_ms))
    }

    /// One pass of the hourly job: purge sessions and attempts, the `jti` that ran out and the events past retention.
    pub fn clean(&self, now_ms: u64, limits: &SessionLimits) -> Result<Cleaned, IdentityError> {
        self.run(self.clean_async(now_ms, limits))
    }
}
