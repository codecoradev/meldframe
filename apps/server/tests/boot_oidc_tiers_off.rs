//! E2.2 with the tiers handled by Meldframe (owner decision of 9 Dec 2026, ADR-0022 note of that date): Gatehouse only
//! authenticates, its scopes are the four of the provider (`openid profile email offline_access`) and it refuses the three
//! tier words, so the server runs with `MELDFRAME_TIER_SCOPES` unset (`off`, the default) and the tiers of an agent are the
//! cap its person sets on the Connected agents screen. The real binary, configured as a deployment is, is walked through the
//! story of a first connection against the fake provider with tokens shaped as Gatehouse's: no credential, the metadata
//! and the challenge, a token whose person has not signed in, a token whose grant waits, the person's approval with Read
//! and Change, `whoami` and a Change tool, a Delete that no approval can free, and the revoke.
//!
//! What this does not run: a real Gatehouse or Claude Code (what either does with the answers below is the owner's run,
//! `docs/epics.md` E2.2), Postgres (the store is in memory), a browser (the cookie jar is the test's), TLS.

mod boot_world;
mod mcp_common;
mod server_process;

use boot_world::*;
use mcp_common::{call, connect_to, frame};
use serde_json::{Value, json};

const FILE: &str = "tiers_off";

async fn body_of(r: reqwest::Response) -> (u16, Option<String>, Value) {
    let status = r.status().as_u16();
    let challenge = r
        .headers()
        .get("www-authenticate")
        .map(|v| v.to_str().unwrap().to_owned());
    (status, challenge, r.json().await.unwrap_or(Value::Null))
}

/// What a client reads before it has any token: a 401 that points at the metadata, the metadata that names Gatehouse and
/// only `offline_access`, and no tier word anywhere, so a request that follows them is one Gatehouse can serve.
#[tokio::test]
async fn with_the_tiers_off_a_client_is_pointed_at_gatehouse_and_asked_for_no_tier_word() {
    let w = up(&[], false).await;
    let metadata = format!("{}/.well-known/oauth-protected-resource/mcp", w.origin);

    let (status, challenge, _) = body_of(w.initialize(None).await).await;
    assert_eq!(status, 401);
    assert_eq!(
        challenge.as_deref(),
        Some(format!("Bearer resource_metadata=\"{metadata}\"").as_str()),
        "no error and no scope when there was no token to judge"
    );

    // A token that is not Gatehouse's is refused with the same pointer and still no scope.
    let (status, challenge, _) = body_of(w.initialize(Some("not-a-token")).await).await;
    let challenge = challenge.expect("a challenge");
    assert_eq!(status, 401);
    assert!(challenge.contains("error=\"invalid_token\""), "{challenge}");
    assert!(challenge.contains(&metadata), "{challenge}");
    assert!(!challenge.contains("scope"), "{challenge}");

    // Both forms of the document name the resource, Gatehouse and `offline_access`, and not one tier word.
    for path in [
        "/.well-known/oauth-protected-resource/mcp",
        "/.well-known/oauth-protected-resource",
    ] {
        let (status, _, doc) = body_of(http().get(w.url(path)).send().await.unwrap()).await;
        assert_eq!(status, 200, "{path}");
        assert_eq!(doc["resource"], format!("{}/mcp", w.origin), "{path}");
        assert_eq!(doc["authorization_servers"], json!([w.idp.issuer()]));
        assert_eq!(doc["scopes_supported"], json!(["offline_access"]), "{doc}");
        assert!(!doc.to_string().contains("meldframe:"), "{doc}");
    }
}

/// The whole first connection of an agent whose token carries no tier word.
#[tokio::test]
async fn an_agent_with_a_gatehouse_token_gets_the_tiers_its_person_picked_and_loses_them_on_revoke()
{
    let w = up(&[], false).await;
    let token = w.token_of("gh_person_1", GATEHOUSE);

    // Nobody has signed in to Meldframe yet: there is no person for the agent to act for, and the words say so.
    let (status, challenge, body) = body_of(w.initialize(Some(&token)).await).await;
    assert_eq!((status, challenge), (403, None), "{body}");
    assert_eq!(body["error"]["code"], "grant_requires_sign_in", "{body}");
    assert!(
        body["error"]["message"].as_str().unwrap().contains("sign"),
        "{body}"
    );

    // The person signs in; the same token now makes a grant that waits, and the words send the person to the screen.
    let cookie = w.sign_in().await;
    let (status, challenge, body) = body_of(w.initialize(Some(&token)).await).await;
    assert_eq!((status, challenge), (403, None), "{body}");
    assert_eq!(body["error"]["code"], "grant_pending", "{body}");
    assert_eq!(body["error"]["retryable"], false);
    assert!(
        body["error"]["message"]
            .as_str()
            .unwrap()
            .contains("Connected agents"),
        "{body}"
    );

    // The screen lists it as waiting, holding Read only until the person picks more; the person approves Read and Change.
    let (status, list) = w.page("GET", "/v1/grants", &cookie, None).await;
    assert_eq!((status, list["total"].clone()), (200, json!(1)), "{list}");
    assert_eq!(list["grants"][0]["state"], "pending", "{list}");
    let id = list["grants"][0]["id"].as_str().unwrap().to_owned();
    let cap = Some(json!({"cap": ["read", "change"]}));
    let path = format!("/v1/grants/{id}/approve");
    let (status, ok) = w.page("POST", &path, &cookie, cap).await;
    assert_eq!(status, 200, "{ok}");
    assert_eq!(ok["grant"]["state"], "active", "{ok}");

    // The token that was waiting is an agent now, and its tiers are the cap and not the token's words.
    let agent = connect_to(&format!("127.0.0.1:{}", w.run.port), &token).await;
    let who = call(&agent, "whoami", json!({})).await;
    assert_eq!(who.body["kind"], "agent", "{}", who.body);
    assert_eq!(who.body["tiers"], json!(["read", "change"]), "{}", who.body);
    assert_eq!(
        who.body["actor"].as_str().unwrap(),
        format!("agent:{id}"),
        "the actor is the grant's"
    );

    // A Change tool works.
    let added = call(
        &agent,
        "apply_commands",
        json!({"file": FILE, "idempotencyKey": "hero-1", "commands": [frame("hero", "Hero")]}),
    )
    .await;
    assert!(!added.is_error, "{}", added.body);

    // A Delete is above the cap: refused for good, no approval opens for the person to answer.
    let deleted = call(
        &agent,
        "apply_commands",
        json!({"file": FILE, "idempotencyKey": "drop-1", "commands": [
            {"type": "removeNode", "id": "hero"}]}),
    )
    .await;
    assert!(deleted.is_error, "{}", deleted.body);
    assert_eq!(
        deleted.body["error"]["code"], "forbidden",
        "{}",
        deleted.body
    );
    let (_, waiting) = w.page("GET", "/v1/approvals", &cookie, None).await;
    assert_eq!(waiting["total"], 0, "{waiting}");

    // The person revokes: the next call of the same token is refused with the code that says what to do, and so is a new
    // connection with it.
    let (status, _) = w
        .page("DELETE", &format!("/v1/grants/{id}"), &cookie, None)
        .await;
    assert_eq!(status, 204);
    let (status, challenge, body) = body_of(w.initialize(Some(&token)).await).await;
    assert_eq!((status, challenge), (403, None), "{body}");
    assert_eq!(body["error"]["code"], "grant_revoked", "{body}");
    let rest = http()
        .post(w.url(&format!("/v1/files/{FILE}/tools/apply_commands")))
        .bearer_auth(&token)
        .json(&json!({"ops": []}))
        .send()
        .await
        .unwrap();
    assert_eq!(body_of(rest).await.2["error"]["code"], "grant_revoked");
}

/// The positive control of the refusal above: the same Delete, from an agent whose person put Delete in the cap, is not
/// refused for the cap but asked for, so the `forbidden` of the first test is about the cap and nothing else.
#[tokio::test]
async fn a_delete_inside_the_cap_waits_for_the_person_where_one_above_it_is_refused() {
    let w = up(&[], false).await;
    let cookie = w.sign_in().await;
    let token = w.token_of("gh_person_1", GATEHOUSE);
    assert_eq!(w.initialize(Some(&token)).await.status(), 403);
    let (_, list) = w.page("GET", "/v1/grants", &cookie, None).await;
    let id = list["grants"][0]["id"].as_str().unwrap().to_owned();
    let cap = Some(json!({"cap": ["read", "change", "delete"]}));
    let path = format!("/v1/grants/{id}/approve");
    assert_eq!(w.page("POST", &path, &cookie, cap).await.0, 200);

    let agent = connect_to(&format!("127.0.0.1:{}", w.run.port), &token).await;
    let who = call(&agent, "whoami", json!({})).await;
    assert_eq!(who.body["tiers"], json!(["read", "change", "delete"]));
    let args = |key: &str, command: Value| json!({"file": FILE, "idempotencyKey": key, "commands": [command]});
    let added = call(
        &agent,
        "apply_commands",
        args("hero-1", frame("hero", "Hero")),
    )
    .await;
    assert!(!added.is_error, "{}", added.body);
    let asked = call(
        &agent,
        "apply_commands",
        args("drop-1", json!({"type": "removeNode", "id": "hero"})),
    )
    .await;
    assert!(asked.is_error, "{}", asked.body);
    assert_eq!(
        asked.body["error"]["code"], "approval_required",
        "{}",
        asked.body
    );
    let (_, waiting) = w.page("GET", "/v1/approvals", &cookie, None).await;
    assert_eq!(waiting["total"], 1, "{waiting}");
}
