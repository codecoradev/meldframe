//! Postgres test setup: a fresh, migrated schema for each store, dropped when the store goes out of scope.
//!
//! Without `DATABASE_URL` the Postgres tests skip, printing `SKIPPED`; with `MELDFRAME_REQUIRE_PG` set (CI does) a
//! missing database is a failure, so a job that lost its Postgres cannot pass by skipping everything.
#![allow(dead_code)]

pub mod build;

use std::sync::atomic::{AtomicU32, Ordering};

use meldframe_auth::SessionLimits;
use meldframe_identity::{
    Admission, AttemptName, DisabledPerson, Grant, GrantId, GrantTicket, IdentityError,
    IdentityStore, LoginAttempt, Membership, NewLoginAttempt, NewSession, Person, PersonId, Purged,
    RevokeAnswer, RevokeJob, Session, SessionName, SignIn, SignedIn, Started, Subject, TierCap,
    TokenClaim, Workspace, WorkspaceId,
};
use meldframe_identity_pg::PgIdentity;
use meldframe_store_pg::PgStore;

static NEXT: AtomicU32 = AtomicU32::new(0);

/// Person number one, and a raw connection to the schema they were made in.
pub fn setup(s: &mut Scratch) -> (SignedIn, Sql) {
    let who = build::person(s, 1);
    let sql = s.sql();
    (who, sql)
}

/// A statement the database must refuse, and refuse for the reason named (a constraint or a message of a guard).
pub fn refused(sql: &mut Sql, statement: &str, why: &str) {
    match sql.exec(statement) {
        Ok(n) => panic!("accepted ({n} rows), wanted a refusal for: {why}\n{statement}"),
        Err(e) => assert!(
            e.contains(why),
            "refused for another reason than {why:?}: {e}\n{statement}"
        ),
    }
}

/// Run `f` on `n` threads, each with its own handle, released together; the answers come back in thread order.
pub fn race<T: Send>(
    scratch: &Scratch,
    n: usize,
    f: impl Fn(usize, PgIdentity) -> T + Sync,
) -> Vec<T> {
    let barrier = std::sync::Barrier::new(n);
    let out = std::sync::Mutex::new(Vec::new());
    std::thread::scope(|s| {
        for i in 0..n {
            let handle = scratch.handle();
            let (barrier, out, f) = (&barrier, &out, &f);
            s.spawn(move || {
                barrier.wait();
                let r = f(i, handle);
                out.lock().unwrap().push((i, r));
            });
        }
    });
    let mut all = out.into_inner().unwrap();
    all.sort_by_key(|(i, _)| *i);
    all.into_iter().map(|(_, r)| r).collect()
}

/// The pool of each test store: small, because the contract runs many cases at once and each has a pool of its own.
const POOL: u32 = 4;

pub fn database_url() -> Option<String> {
    let url = std::env::var("DATABASE_URL").ok().filter(|u| !u.is_empty());
    if url.is_none() && std::env::var_os("MELDFRAME_REQUIRE_PG").is_some() {
        panic!("MELDFRAME_REQUIRE_PG is set but DATABASE_URL is not");
    }
    url
}

/// A schema name that no other test, process or earlier run uses.
pub fn unique_schema() -> String {
    format!(
        "idpg_{}_{}_{}",
        std::process::id(),
        NEXT.fetch_add(1, Ordering::Relaxed),
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map_or(0, |d| d.as_nanos())
    )
}

/// An identity store on a schema of its own, dropped with it.
pub struct Scratch {
    id: PgIdentity,
    url: String,
    pub schema: String,
}

impl Scratch {
    pub fn new(url: &str) -> Self {
        let schema = unique_schema();
        let store =
            PgStore::connect_in_schema_sized(url, &schema, POOL).expect("connect and migrate");
        Scratch {
            id: PgIdentity::new(store),
            url: url.to_string(),
            schema,
        }
    }

    /// The same store, sharing the pool: one more handle for a thread.
    pub fn handle(&self) -> PgIdentity {
        self.id.clone()
    }

    /// A second connection, with a pool of its own, to the same schema: another process, or a restart.
    pub fn reconnect(&self) -> PgIdentity {
        let store =
            PgStore::connect_in_schema_sized(&self.url, &self.schema, POOL).expect("reconnect");
        PgIdentity::new(store)
    }

    /// A plain connection to the schema for a statement the adapter has no call for (a corrupt row, a schema check).
    pub fn sql(&self) -> Sql {
        Sql::new(&self.url, &self.schema)
    }

    pub fn url(&self) -> &str {
        &self.url
    }
}

impl std::ops::Deref for Scratch {
    type Target = PgIdentity;
    fn deref(&self) -> &PgIdentity {
        &self.id
    }
}

impl Drop for Scratch {
    fn drop(&mut self) {
        let _ = PgStore::drop_schema(&self.url, &self.schema);
    }
}

/// A store on an empty, migrated schema of its own, or `None` when there is no database.
pub fn fresh() -> Option<Scratch> {
    Some(Scratch::new(&database_url()?))
}

/// A blocking connection for raw statements, on its own small runtime.
pub struct Sql {
    rt: tokio::runtime::Runtime,
    conn: sqlx::PgConnection,
}

impl Sql {
    pub fn new(url: &str, schema: &str) -> Self {
        use sqlx::Connection;
        let rt = tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()
            .expect("runtime");
        let mut conn = rt
            .block_on(sqlx::PgConnection::connect(url))
            .expect("connect");
        rt.block_on(async {
            sqlx::query(&format!("set search_path to \"{schema}\""))
                .execute(&mut conn)
                .await
        })
        .expect("search path");
        Sql { rt, conn }
    }

    /// Run a statement; the number of rows it touched, or the message of the database's refusal.
    pub fn exec(&mut self, sql: &str) -> Result<u64, String> {
        self.rt
            .block_on(sqlx::query(sql).execute(&mut self.conn))
            .map(|r| r.rows_affected())
            .map_err(|e| e.to_string())
    }

    /// The first column of the first row as text, or `None` for no row or a null.
    pub fn text(&mut self, sql: &str) -> Option<String> {
        use sqlx::Row;
        let row = self
            .rt
            .block_on(sqlx::query(sql).fetch_optional(&mut self.conn))
            .expect("query")?;
        row.try_get::<Option<String>, _>(0).expect("text column")
    }

    /// The first column of the first row as a number.
    pub fn number(&mut self, sql: &str) -> i64 {
        use sqlx::Row;
        let row = self
            .rt
            .block_on(sqlx::query(sql).fetch_one(&mut self.conn))
            .expect("query");
        row.try_get::<i64, _>(0).expect("number column")
    }
}

impl IdentityStore for Scratch {
    fn allow_subject(&mut self, subject: &Subject) -> Result<(), IdentityError> {
        self.id.allow_subject(subject)
    }
    fn is_allowed(&self, subject: &Subject) -> Result<bool, IdentityError> {
        self.id.is_allowed(subject)
    }
    fn sign_in(&mut self, claim: SignIn) -> Result<SignedIn, IdentityError> {
        self.id.sign_in(claim)
    }
    fn person(&self, id: &PersonId) -> Result<Option<Person>, IdentityError> {
        self.id.person(id)
    }
    fn person_by_subject(&self, subject: &Subject) -> Result<Option<Person>, IdentityError> {
        self.id.person_by_subject(subject)
    }
    fn workspace(&self, id: &WorkspaceId) -> Result<Option<Workspace>, IdentityError> {
        self.id.workspace(id)
    }
    fn memberships_of(&self, person: &PersonId) -> Result<Vec<Membership>, IdentityError> {
        self.id.memberships_of(person)
    }
    fn disable(&mut self, person: &PersonId, now_ms: u64) -> Result<DisabledPerson, IdentityError> {
        self.id.disable(person, now_ms)
    }
    fn start_session(
        &mut self,
        new: NewSession,
        now_ms: u64,
        limits: &SessionLimits,
    ) -> Result<Started, IdentityError> {
        self.id.start_session(new, now_ms, limits)
    }
    fn find_session(
        &self,
        name: &SessionName,
        now_ms: u64,
        limits: &SessionLimits,
    ) -> Result<Option<Session>, IdentityError> {
        self.id.find_session(name, now_ms, limits)
    }
    fn sessions_of(
        &self,
        person: &PersonId,
        now_ms: u64,
        limits: &SessionLimits,
    ) -> Result<Vec<Session>, IdentityError> {
        self.id.sessions_of(person, now_ms, limits)
    }
    fn touch_session(
        &mut self,
        name: &SessionName,
        at_ms: u64,
        limits: &SessionLimits,
    ) -> Result<(), IdentityError> {
        self.id.touch_session(name, at_ms, limits)
    }
    fn end_session(&mut self, name: &SessionName, now_ms: u64) -> Result<bool, IdentityError> {
        self.id.end_session(name, now_ms)
    }
    fn end_sessions_of(
        &mut self,
        person: &PersonId,
        now_ms: u64,
    ) -> Result<Vec<SessionName>, IdentityError> {
        self.id.end_sessions_of(person, now_ms)
    }
    fn end_for_logout(
        &mut self,
        issuer: &str,
        sub: Option<&str>,
        sid: Option<&str>,
        now_ms: u64,
    ) -> Result<Vec<SessionName>, IdentityError> {
        self.id.end_for_logout(issuer, sub, sid, now_ms)
    }
    fn begin_login(
        &mut self,
        name: &AttemptName,
        attempt: NewLoginAttempt,
        now_ms: u64,
    ) -> Result<(), IdentityError> {
        self.id.begin_login(name, attempt, now_ms)
    }
    fn take_login(&mut self, name: &AttemptName) -> Result<Option<LoginAttempt>, IdentityError> {
        self.id.take_login(name)
    }
    fn admit_token(
        &mut self,
        claim: &TokenClaim,
        ticket: &GrantTicket,
        now_ms: u64,
    ) -> Result<Admission, IdentityError> {
        self.id.admit_token(claim, ticket, now_ms)
    }
    fn grant(&self, id: &GrantId) -> Result<Option<Grant>, IdentityError> {
        self.id.grant(id)
    }
    fn grants_of(&self, person: &PersonId) -> Result<Vec<Grant>, IdentityError> {
        self.id.grants_of(person)
    }
    fn approve_grant(
        &mut self,
        person: &PersonId,
        id: &GrantId,
        cap: TierCap,
        now_ms: u64,
    ) -> Result<Grant, IdentityError> {
        self.id.approve_grant(person, id, cap, now_ms)
    }
    fn deny_grant(
        &mut self,
        person: &PersonId,
        id: &GrantId,
        now_ms: u64,
    ) -> Result<Grant, IdentityError> {
        self.id.deny_grant(person, id, now_ms)
    }
    fn revoke_grant(
        &mut self,
        person: &PersonId,
        id: &GrantId,
        now_ms: u64,
    ) -> Result<Grant, IdentityError> {
        self.id.revoke_grant(person, id, now_ms)
    }
    fn allow_again(
        &mut self,
        person: &PersonId,
        id: &GrantId,
        cap: TierCap,
        ticket: &GrantTicket,
        now_ms: u64,
    ) -> Result<Grant, IdentityError> {
        self.id.allow_again(person, id, cap, ticket, now_ms)
    }
    fn due_revokes(&self, now_ms: u64, limit: usize) -> Result<Vec<RevokeJob>, IdentityError> {
        self.id.due_revokes(now_ms, limit)
    }
    fn record_revoke(
        &mut self,
        id: &GrantId,
        answer: RevokeAnswer,
        now_ms: u64,
    ) -> Result<Grant, IdentityError> {
        self.id.record_revoke(id, answer, now_ms)
    }
    fn retry_revoke(
        &mut self,
        person: &PersonId,
        id: &GrantId,
        now_ms: u64,
    ) -> Result<Grant, IdentityError> {
        self.id.retry_revoke(person, id, now_ms)
    }
    fn purge(&mut self, now_ms: u64, limits: &SessionLimits) -> Result<Purged, IdentityError> {
        self.id.purge(now_ms, limits)
    }
}
