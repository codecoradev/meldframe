//! The sign-in routes over the Postgres adapter of the identity seam and its auth log. They skip, printing `SKIPPED`,
//! without `DATABASE_URL`; `MELDFRAME_REQUIRE_PG=1` makes a skip a failure. Each test makes a schema of its own.
//!
//! The tests are synchronous and own the runtime: a store that has its own runtime must not be dropped inside another.

mod common;

use common::signin::*;
use meldframe_identity::{PersonId, SignupPolicy};
use meldframe_identity_pg::{EventKind, PgIdentity};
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
            "signin_{}_{}",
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
fn a_login_over_postgres_makes_a_person_a_session_and_an_event_that_outlive_the_process() {
    let Some(url) = database_url() else {
        return eprintln!("SKIPPED signin_pg: DATABASE_URL is not set");
    };
    let schema = Schema::new(&url);
    let rt = runtime();
    let id = schema.store();
    let w = rt.block_on(start_over(Setup::open(), id.clone(), id.clone()));
    let mut b = Browser::new();
    let out = rt.block_on(b.sign_in(&w));
    assert_eq!(out.location(), "/");
    let cookie = b.session(&w).expect("a session cookie");
    let principal = rt
        .block_on(w.who(&cookie))
        .expect("the cookie is a session");
    let actor = principal.as_person().unwrap().actor().to_owned();
    let person = PersonId::from_actor(&actor).unwrap();
    let events = id.events_of(&person, 10).unwrap();
    assert_eq!(events.len(), 1);
    assert_eq!(
        (events[0].kind, events[0].code.as_str()),
        (EventKind::SignIn, "signed_up")
    );
    drop(w);
    drop(id);
    // A new process: the same schema, new routes. The cookie is still a session of the same person.
    let again = schema.store();
    let w2 = rt.block_on(start_over(Setup::open(), again.clone(), again.clone()));
    let principal = rt
        .block_on(w2.who(&cookie))
        .expect("the session survived the restart");
    assert_eq!(principal.as_person().unwrap().actor(), actor);
    drop(w2);
    drop(again);
    drop(rt);
}

#[test]
fn a_refused_sign_in_over_postgres_is_one_row_a_day_and_no_session() {
    let Some(url) = database_url() else {
        return eprintln!("SKIPPED signin_pg: DATABASE_URL is not set");
    };
    let schema = Schema::new(&url);
    let rt = runtime();
    let id = schema.store();
    let w = rt.block_on(start_over(
        Setup::new(SignupPolicy::Allowlist),
        id.clone(),
        id.clone(),
    ));
    let mut b = Browser::new();
    for _ in 0..2 {
        let out = rt.block_on(b.sign_in(&w));
        assert_eq!(out.login_error().as_deref(), Some("signup_closed"));
        assert!(b.session(&w).is_none());
    }
    let refused = id.refused(10).unwrap();
    assert_eq!(refused.len(), 1);
    assert_eq!(refused[0].subject, PERSON);
    drop(w);
    drop(id);
    drop(rt);
}

#[test]
fn the_eleventh_session_over_postgres_ends_the_oldest_in_the_store_and_the_index() {
    let Some(url) = database_url() else {
        return eprintln!("SKIPPED signin_pg: DATABASE_URL is not set");
    };
    let schema = Schema::new(&url);
    let rt = runtime();
    let id = schema.store();
    let w = rt.block_on(start_over(Setup::open(), id.clone(), id.clone()));
    let mut first = None;
    for n in 0..11 {
        let mut b = Browser::at(&format!("10.0.7.{n}:1"));
        let out = rt.block_on(b.sign_in(&w));
        assert_eq!(out.location(), "/", "{n}");
        let cookie = b.session(&w).unwrap();
        w.time.advance(1);
        if n == 0 {
            assert!(rt.block_on(w.who(&cookie)).is_some());
            first = Some(cookie);
        }
    }
    assert!(rt.block_on(w.who(&first.unwrap())).is_none());
    drop(w);
    drop(id);
    drop(rt);
}
