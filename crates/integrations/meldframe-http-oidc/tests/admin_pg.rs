//! The admin commands and the janitor over the Postgres adapter of the identity seam and its auth log. They skip, printing
//! `SKIPPED`, without `DATABASE_URL`; `MELDFRAME_REQUIRE_PG=1` makes a skip a failure. Each test makes a schema of its own.
//!
//! The tests are synchronous and own the runtime: a store that has its own runtime must not be dropped inside another.

mod common;

use common::admin::*;
use common::signin::*;
use meldframe_identity::SignupPolicy;
use meldframe_identity_pg::PgIdentity;
use meldframe_store_pg::PgStore;
use std::sync::atomic::{AtomicU32, Ordering};

static NEXT: AtomicU32 = AtomicU32::new(0);

fn database_url() -> Option<String> {
    let url = std::env::var("DATABASE_URL").ok().filter(|u| !u.is_empty());
    if url.is_none() && std::env::var_os("MELDFRAME_REQUIRE_PG").is_some() {
        panic!("MELDFRAME_REQUIRE_PG is set but DATABASE_URL is not");
    }
    url
}

/// A migrated schema of its own, dropped with the value.
struct Schema {
    url: String,
    name: String,
}

impl Schema {
    fn new(url: &str) -> Self {
        let name = format!(
            "admin_{}_{}",
            std::process::id(),
            NEXT.fetch_add(1, Ordering::Relaxed)
        );
        Schema {
            url: url.to_owned(),
            name,
        }
    }
    fn store(&self) -> PgIdentity {
        let store = PgStore::connect_in_schema_sized(&self.url, &self.name, 4).expect("connect");
        PgIdentity::new(store)
    }
}

impl Drop for Schema {
    fn drop(&mut self) {
        let _ = PgStore::drop_schema(&self.url, &self.name);
    }
}

fn runtime() -> tokio::runtime::Runtime {
    tokio::runtime::Builder::new_multi_thread()
        .worker_threads(2)
        .enable_all()
        .build()
        .expect("a runtime")
}

#[test]
fn disable_person_over_postgres_ends_sessions_and_grants_and_writes_its_rows() {
    let Some(url) = database_url() else {
        return eprintln!("SKIPPED admin_pg: DATABASE_URL is not set");
    };
    let schema = Schema::new(&url);
    let rt = runtime();
    let id = schema.store();
    let w = rt.block_on(start_over(Setup::open(), id.clone(), id.clone()));
    let reader = id.clone();
    let rows = move |person: &meldframe_identity::PersonId| {
        reader
            .events_of(person, 100)
            .unwrap()
            .into_iter()
            .map(|e| (e.kind, e.code))
            .collect()
    };
    rt.block_on(disable_scenario(&w, rows));
    drop(w);
    drop(id);
    drop(rt);
}

#[test]
fn list_refused_and_allow_subject_over_postgres_take_a_subject_from_refused_to_signed_in() {
    let Some(url) = database_url() else {
        return eprintln!("SKIPPED admin_pg: DATABASE_URL is not set");
    };
    let schema = Schema::new(&url);
    let rt = runtime();
    let id = schema.store();
    let w = rt.block_on(start_over(
        Setup::new(SignupPolicy::Allowlist),
        id.clone(),
        id.clone(),
    ));
    rt.block_on(refused_scenario(&w));
    drop(w);
    drop(id);
    drop(rt);
}

#[test]
fn the_janitor_over_postgres_removes_ended_and_expired_sessions_and_keeps_the_rest() {
    let Some(url) = database_url() else {
        return eprintln!("SKIPPED admin_pg: DATABASE_URL is not set");
    };
    let schema = Schema::new(&url);
    let rt = runtime();
    let id = schema.store();
    let w = rt.block_on(start_over(Setup::open(), id.clone(), id.clone()));
    let (_a, _) = rt.block_on(signed_in(&w));
    let (_b, cookie_b) = rt.block_on(signed_in(&w));
    let janitor = w.routes.janitor();

    // Nothing has ended and nothing is old: a pass removes nothing and ends no session that is live.
    let nothing = janitor.pass().expect("a pass");
    assert_eq!(
        (nothing.sessions, nothing.attempts, nothing.events),
        (0, 0, 0)
    );
    assert!(rt.block_on(w.who(&cookie_b)).is_some());

    // A day and an hour on, both sessions are over their absolute limit: the rows go.
    w.time.advance(25 * 3600);
    let swept = janitor.pass().expect("a pass");
    assert_eq!(swept.sessions, 2);
    assert_eq!(
        swept.events, 0,
        "the rows are a day old, and the log keeps them 90 days"
    );
    // The purge of events over Postgres is not moved by the test clock: the table's trigger measures the retention on
    // the database's own clock, and the sign-ins of these tests are dated 2027. `meldframe-identity-pg`'s own tests
    // (`events.rs`, `purge.rs`) hold it with rows the database finds old; this test holds the wiring.
    drop(w);
    drop(id);
    drop(rt);
}
