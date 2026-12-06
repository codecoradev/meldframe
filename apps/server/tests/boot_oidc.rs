//! ADR-0022, slice 13a: the real `meldframe-server` binary, configured as a deployment is (the public origin, the
//! provider, the web client and its secret in the environment, no database), walks the whole of M2 over a real socket
//! against the fake identity provider: a person signs in, `GET /v1/session` says who, an agent's token is told its grant
//! waits, the person approves it, the agent calls `whoami` over MCP and asks to delete a frame, the person answers that
//! approval, and the person signs out. What this does not run: Postgres (the store is in memory), a real provider, a
//! browser (the cookie jar is the test's), TLS (an `http` loopback origin, so the cookies lose their `__Host-` prefix).

mod boot_world;
mod mcp_common;
mod server_process;

use boot_world::*;
use mcp_common::{call, connect_to};
use serde_json::{Value, json};

#[tokio::test]
async fn a_person_signs_in_approves_an_agent_answers_its_delete_and_signs_out() {
    let w = up(&[], false).await;
    assert!(
        w.run.lines.iter().all(|l| !l.contains(SECRET)),
        "{:?}",
        w.run.lines
    );

    // Nobody is signed in: the session route says so.
    let (status, _) = w.page("GET", "/v1/session", "x=y", None).await;
    assert_eq!(status, 401);

    let cookie = w.sign_in().await;
    let (status, me) = w.page("GET", "/v1/session", &cookie, None).await;
    assert_eq!(status, 200, "{me}");
    assert!(me["actor"].as_str().unwrap().starts_with("person:per_"));
    assert!(me["workspace"].as_str().unwrap().starts_with("ws_"));
    let tiers: Vec<_> = me["tiers"].as_array().unwrap().iter().collect();
    assert_eq!(tiers.len(), 3, "a person holds every tier: {me}");

    // The agent's token is told its grant waits for a person; the person finds it and approves it.
    let token = w.token();
    let pending = http()
        .post(w.url("/mcp"))
        .bearer_auth(&token)
        .header("content-type", "application/json")
        .header("accept", "application/json, text/event-stream")
        .body(r#"{"jsonrpc":"2.0","id":1,"method":"initialize","params":{"protocolVersion":"2025-11-25","capabilities":{},"clientInfo":{"name":"probe","version":"0"}}}"#)
        .send()
        .await
        .unwrap();
    assert_eq!(pending.status(), 403);
    let body: Value = pending.json().await.unwrap();
    assert_eq!(body["error"]["code"], "grant_pending", "{body}");

    let (status, list) = w.page("GET", "/v1/grants", &cookie, None).await;
    assert_eq!((status, list["total"].clone()), (200, json!(1)), "{list}");
    let id = list["grants"][0]["id"].as_str().unwrap().to_owned();
    let cap = Some(json!({"cap": ["read", "change", "delete"]}));
    let (status, ok) = w
        .page("POST", &format!("/v1/grants/{id}/approve"), &cookie, cap)
        .await;
    assert_eq!(
        (status, ok["grant"]["state"].clone()),
        (200, json!("active")),
        "{ok}"
    );

    // The agent is somebody now: `whoami` over MCP, with the bearer token.
    let agent = connect_to(&format!("127.0.0.1:{}", w.run.port), &token).await;
    let who = call(&agent, "whoami", json!({})).await;
    assert_eq!(who.body["kind"], "agent", "{}", who.body);

    // It writes a frame, which a person's workspace takes, and asks to delete it, which waits for the person.
    let rest = |ops: Value| {
        http()
            .post(w.url("/v1/files/f/tools/apply_commands"))
            .bearer_auth(&token)
            .json(&json!({ "ops": ops }))
            .send()
    };
    let add = json!([{"key": "add-1", "command": {"type": "addNode",
        "node": {"id": "hero", "type": "frame", "name": "Hero", "w": 800, "h": 400}}}]);
    let wrote = rest(add).await.unwrap();
    assert_eq!(wrote.status(), 200);
    let del = json!([{"key": "del-1", "command": {"type": "removeNode", "id": "hero"}}]);
    let asked: Value = rest(del.clone()).await.unwrap().json().await.unwrap();
    assert_eq!(asked["error"]["code"], "approval_required", "{asked}");
    let approval = asked["error"]["approvalId"].as_str().unwrap().to_owned();

    let (status, waiting) = w.page("GET", "/v1/approvals", &cookie, None).await;
    assert_eq!(
        (status, waiting["total"].clone()),
        (200, json!(1)),
        "{waiting}"
    );
    let decide = Some(json!({"decision": "approve"}));
    let path = format!("/v1/approvals/{approval}/decision");
    let (status, said) = w.page("POST", &path, &cookie, decide).await;
    assert_eq!(status, 200, "{said}");
    let retry: Value = rest(del).await.unwrap().json().await.unwrap();
    assert_eq!(retry["accepted"][0]["written"], true, "{retry}");

    // Sign out: the cookie is dead and the session route says so.
    let (status, _) = w.page("POST", "/v1/session/logout", &cookie, None).await;
    assert_eq!(status, 204);
    let (status, _) = w.page("GET", "/v1/session", &cookie, None).await;
    assert_eq!(status, 401);
    // The agent's grant is the person's to end and outlives their sign-in.
    let who = call(&agent, "whoami", json!({})).await;
    assert_eq!(who.body["kind"], "agent");
}

/// A development build may hold both ways in: a development token is what it says it is, and an access token that is not
/// in the table goes on to the grant table and is told its grant waits.
#[cfg(feature = "dev-tokens")]
#[tokio::test]
async fn development_tokens_and_the_sign_in_routes_live_side_by_side_in_a_development_build() {
    let w = up(&[], true).await;
    let dev = http()
        .get(w.url("/v1/files/f/batches"))
        .bearer_auth(server_process::TOKEN)
        .send()
        .await
        .unwrap();
    assert_eq!(dev.status(), 200);
    let cookie = w.sign_in().await;
    let (status, _) = w.page("GET", "/v1/session", &cookie, None).await;
    assert_eq!(status, 200);
    let stranger = http()
        .get(w.url("/v1/files/f/batches"))
        .bearer_auth(w.token())
        .send()
        .await
        .unwrap();
    assert_eq!(stranger.status(), 403);
}

/// Without a trusted proxy the address of a client is the socket's, so a header that names another address buys no new
/// rate window: the eleventh login in a minute is refused whatever it claims to be.
#[tokio::test]
async fn a_forwarded_header_is_not_believed_unless_the_proxy_is_trusted() {
    let w = up(&[], false).await;
    let mut last = 0;
    for n in 0..12 {
        let r = http()
            .get(w.url("/v1/auth/login"))
            .header("x-forwarded-for", format!("203.0.113.{n}"))
            .send()
            .await
            .unwrap();
        last = r.status().as_u16();
    }
    assert_eq!(last, 429);
}

/// The same header from a proxy the operator listed is believed: each client it names has a window of its own.
#[tokio::test]
async fn a_forwarded_header_of_a_listed_proxy_gives_each_client_its_own_window() {
    let w = up(&[("MELDFRAME_TRUSTED_PROXIES", "127.0.0.1")], false).await;
    for n in 0..12 {
        let r = http()
            .get(w.url("/v1/auth/login"))
            .header("x-forwarded-for", format!("203.0.113.{n}"))
            .send()
            .await
            .unwrap();
        assert_eq!(r.status(), 303, "client {n}");
    }
    let err = server_process::fails_with(&[("MELDFRAME_TRUSTED_PROXIES", "not-an-address")], false);
    assert!(err.contains("MELDFRAME_TRUSTED_PROXIES"), "{err}");
}

/// Ending a grant denies what its agent had waiting: the approval is no longer pending, and the person's list is empty.
#[tokio::test]
async fn revoking_a_grant_denies_the_approvals_its_agent_had_waiting() {
    let w = up(&[], false).await;
    let cookie = w.sign_in().await;
    let token = w.token();
    let rest = |ops: Value| {
        http()
            .post(w.url("/v1/files/f/tools/apply_commands"))
            .bearer_auth(&token)
            .json(&json!({ "ops": ops }))
            .send()
    };
    // The first call makes the grant, which waits; the person approves it with every tier.
    assert_eq!(rest(json!([])).await.unwrap().status(), 403);
    let (_, list) = w.page("GET", "/v1/grants", &cookie, None).await;
    let id = list["grants"][0]["id"].as_str().unwrap().to_owned();
    let cap = Some(json!({"cap": ["read", "change", "delete"]}));
    let path = format!("/v1/grants/{id}/approve");
    assert_eq!(w.page("POST", &path, &cookie, cap).await.0, 200);
    let add = json!([{"key": "add-1", "command": {"type": "addNode",
        "node": {"id": "hero", "type": "frame", "name": "Hero", "w": 800, "h": 400}}}]);
    assert_eq!(rest(add).await.unwrap().status(), 200);
    let del = json!([{"key": "del-1", "command": {"type": "removeNode", "id": "hero"}}]);
    let asked: Value = rest(del).await.unwrap().json().await.unwrap();
    assert_eq!(asked["error"]["code"], "approval_required", "{asked}");
    let (_, waiting) = w.page("GET", "/v1/approvals", &cookie, None).await;
    assert_eq!(waiting["total"], 1);

    let (status, _) = w
        .page("DELETE", &format!("/v1/grants/{id}"), &cookie, None)
        .await;
    assert_eq!(status, 204);
    let (_, waiting) = w.page("GET", "/v1/approvals", &cookie, None).await;
    assert_eq!(waiting["total"], 0, "{waiting}");
}

#[tokio::test]
async fn a_server_with_nothing_to_sign_in_with_does_not_start() {
    let err = server_process::fails_with(&[], false);
    assert!(err.contains("no way to sign in"), "{err}");
    assert!(err.contains("MELDFRAME_OIDC_ISSUER"), "{err}");
}
