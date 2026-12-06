//! ADR-0022, slice 13a, over Postgres: the real binary with `DATABASE_URL` keeps people, sessions and grants in the
//! database, so a restart of the server loses none of them. A scratch database is made for the run and dropped at the end
//! (the binary applies the migrations to the `public` schema of the database it is given, so it needs one of its own).
//! Skips with a printed `SKIPPED` without `DATABASE_URL`; `MELDFRAME_REQUIRE_PG=1` makes that a failure.

mod boot_world;
mod mcp_common;
mod server_process;

use boot_world::*;
use serde_json::json;
use sqlx::Connection;
use sqlx::postgres::PgConnection;

fn database_url() -> Option<String> {
    let url = std::env::var("DATABASE_URL").ok().filter(|u| !u.is_empty());
    if url.is_none() && std::env::var_os("MELDFRAME_REQUIRE_PG").is_some() {
        panic!("MELDFRAME_REQUIRE_PG is set but DATABASE_URL is not");
    }
    url
}

/// `url` with its database replaced by `name`.
fn with_database(url: &str, name: &str) -> String {
    let (head, _) = url.rsplit_once('/').expect("a database url has a path");
    format!("{head}/{name}")
}

#[tokio::test]
async fn a_session_and_a_grant_survive_a_restart_of_the_server() {
    let Some(admin) = database_url() else {
        println!("SKIPPED: DATABASE_URL is not set");
        return;
    };
    let name = format!(
        "boot_{}_{}",
        std::process::id(),
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map_or(0, |d| d.as_nanos())
    );
    let mut conn = PgConnection::connect(&admin).await.unwrap();
    sqlx::query(&format!("CREATE DATABASE {name}"))
        .execute(&mut conn)
        .await
        .unwrap();
    let scratch = with_database(&admin, &name);

    let outcome = std::panic::AssertUnwindSafe(walk(&scratch));
    let result = futures_util::FutureExt::catch_unwind(outcome).await;

    sqlx::query(&format!("DROP DATABASE {name} WITH (FORCE)"))
        .execute(&mut conn)
        .await
        .unwrap();
    if let Err(panic) = result {
        std::panic::resume_unwind(panic);
    }
}

async fn walk(database: &str) {
    let mut w = up(&[("DATABASE_URL", database)], false).await;
    assert!(
        w.run.lines.iter().all(|l| !l.contains(database)),
        "the server printed the database url: {:?}",
        w.run.lines
    );
    let cookie = w.sign_in().await;
    let (status, me) = w.page("GET", "/v1/session", &cookie, None).await;
    assert_eq!(status, 200, "{me}");

    // An agent asks, and the person approves it: a grant in the database.
    let token = w.token();
    let url = w.url("/v1/files/f/tools/apply_commands");
    let ask = |t: &str| {
        http()
            .post(&url)
            .bearer_auth(t)
            .json(
                &json!({"ops": [{"key": "add-1", "command": {"type": "addNode",
                "node": {"id": "hero", "type": "frame", "name": "Hero", "w": 800, "h": 400}}}]}),
            )
            .send()
    };
    assert_eq!(ask(&token).await.unwrap().status(), 403);
    let (_, list) = w.page("GET", "/v1/grants", &cookie, None).await;
    let id = list["grants"][0]["id"].as_str().unwrap().to_owned();
    let cap = Some(json!({"cap": ["read", "change"]}));
    let path = format!("/v1/grants/{id}/approve");
    assert_eq!(w.page("POST", &path, &cookie, cap).await.0, 200);
    assert_eq!(ask(&token).await.unwrap().status(), 200);

    w.restart();

    // Same cookie, same person: the session was in the database and not in the process. The grant too.
    let (status, again) = w.page("GET", "/v1/session", &cookie, None).await;
    assert_eq!(status, 200, "{again}");
    assert_eq!(again["actor"], me["actor"]);
    assert_eq!(ask(&token).await.unwrap().status(), 200, "the grant lives");
    let (_, list) = w.page("GET", "/v1/grants", &cookie, None).await;
    assert_eq!(list["total"], 1, "{list}");

    // And a sign-out is as durable: the cookie is dead after another restart.
    assert_eq!(
        w.page("POST", "/v1/session/logout", &cookie, None).await.0,
        204
    );
    w.restart();
    let (status, _) = w.page("GET", "/v1/session", &cookie, None).await;
    assert_eq!(status, 401);
}
