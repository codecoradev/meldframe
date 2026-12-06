//! Sign out and back-channel logout over the Postgres adapter of the identity seam: the same routes as `logout.rs` and
//! `backchannel.rs`, with the store and the log in a schema of the test's own. They skip, printing `SKIPPED`, without
//! `DATABASE_URL`; `MELDFRAME_REQUIRE_PG=1` makes a skip a failure.
//!
//! The tests are synchronous and own the runtime: a store that has its own runtime must not be dropped inside another.

mod common;

use common::signin::*;
use common::signout::*;
use meldframe_http_oidc::SignOutConfig;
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
            "signout_{}_{}",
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

async fn signed_in(r: &Rig<PgIdentity, PgIdentity>) -> (Browser, String) {
    let mut b = Browser::new();
    let out = b.sign_in(&r.w).await;
    assert_eq!(out.status, 303, "{}", out.body);
    let cookie = b.session(&r.w).expect("a session cookie");
    (b, cookie)
}

#[test]
fn signing_out_over_postgres_ends_this_session_or_all_of_them_and_writes_its_rows() {
    let Some(url) = database_url() else {
        return eprintln!("SKIPPED signout_pg: DATABASE_URL is not set");
    };
    let schema = Schema::new(&url);
    let rt = runtime();
    let id = schema.store();
    rt.block_on(async {
        let r = rig_over(
            Setup::open(),
            SignOutConfig::default(),
            id.clone(),
            id.clone(),
        )
        .await;
        let (mut a, cookie_a) = signed_in(&r).await;
        let (_b, cookie_b) = signed_in(&r).await;
        let (_c, cookie_c) = signed_in(&r).await;
        let person = common::admin::person_of(&r.w, &cookie_a).await;

        assert_eq!(r.logout(&mut a, "").await.status, 204);
        assert!(!r.live(&cookie_a).await);
        assert!(r.live(&cookie_b).await && r.live(&cookie_c).await);

        let mut b = Browser::new();
        b.jar.insert("__Host-mf_sid".to_owned(), cookie_b.clone());
        assert_eq!(r.logout(&mut b, r#"{"all": true}"#).await.status, 204);
        assert!(!r.live(&cookie_b).await);
        assert!(
            !r.live(&cookie_c).await,
            "all ends the other browser's session too"
        );

        let codes: Vec<String> = id
            .events_of(&person, 100)
            .unwrap()
            .into_iter()
            .map(|e| e.code)
            .collect();
        assert!(codes.contains(&"signed_out".to_owned()), "{codes:?}");
        assert!(
            codes.contains(&"signed_out_everywhere".to_owned()),
            "{codes:?}"
        );
    });
    drop(id);
    drop(rt);
}

#[test]
fn a_back_channel_logout_over_postgres_ends_the_sessions_of_its_sid_and_then_of_its_subject() {
    let Some(url) = database_url() else {
        return eprintln!("SKIPPED signout_pg: DATABASE_URL is not set");
    };
    let schema = Schema::new(&url);
    let rt = runtime();
    let id = schema.store();
    rt.block_on(async {
        let r = rig_over(
            Setup::open(),
            SignOutConfig::default(),
            id.clone(),
            id.clone(),
        )
        .await;
        let (_a, cookie_a) = signed_in(&r).await;
        let (_b, cookie_b) = signed_in(&r).await;
        let sid_a = r.sid_of(&cookie_a).expect("a sid");
        let control = r.w.idp.control();

        let sid = control
            .deliver_logout(common::WEB, Some("gh_person_1"), Some(&sid_a))
            .await;
        assert_eq!(sid.unwrap().status, Some(200));
        assert!(!r.live(&cookie_a).await);
        assert!(r.live(&cookie_b).await, "a sid names one sign-in");

        let sub = control
            .deliver_logout(common::WEB, Some("gh_person_1"), Some("sid-nobody-has"))
            .await;
        assert_eq!(sub.unwrap().status, Some(200));
        assert!(
            !r.live(&cookie_b).await,
            "an unknown sid fails closed to the subject"
        );
    });
    drop(id);
    drop(rt);
}
