//! The grant revoke endpoint: what Meldframe's server sends Gatehouse when a person revokes an agent's grant, as the
//! fake takes it. The path and the body shape are the ADR's (`{user_sub, client_id}` answered `revoked`); the path is the
//! fake's own, because the ADR does not know the real one (M2 S0).

mod common;

use base64::Engine as _;
use common::*;
use meldframe_fake_idp::{FakeIdp, Fault, Reply, request};
use meldframe_oidc::TierMode;
use serde_json::{Value, json};

const SUB: &str = "gh_person_1";

async fn call(idp: &FakeIdp, auth: Option<(&str, &str)>, kind: &str, body: &[u8]) -> Reply {
    let basic = auth.map(|(id, secret)| {
        format!(
            "Basic {}",
            base64::engine::general_purpose::STANDARD.encode(format!("{id}:{secret}"))
        )
    });
    let mut headers = vec![("Content-Type", kind)];
    if let Some(basic) = &basic {
        headers.push(("Authorization", basic));
    }
    request(
        "POST",
        &idp.url("/grants/revoke"),
        &headers,
        body,
        std::time::Duration::from_secs(5),
    )
    .await
    .expect("a reply")
}

async fn revoke(idp: &FakeIdp, sub: &str, client: &str) -> Reply {
    let body = json!({"user_sub": sub, "client_id": client}).to_string();
    call(
        idp,
        Some((WEB, SECRET)),
        "application/json",
        body.as_bytes(),
    )
    .await
}

/// The agent signs in for `offline_access` and gets a refresh token, which is returned with the access token.
async fn agent_with_refresh(idp: &FakeIdp) -> (String, String) {
    let tokens = agent_login(idp, &["offline_access"]).await;
    (
        text(&tokens, "access_token"),
        text(&tokens, "refresh_token"),
    )
}

async fn refresh(idp: &FakeIdp, token: &str) -> Reply {
    let form = [
        ("grant_type", "refresh_token"),
        ("refresh_token", token),
        ("client_id", AGENT),
    ];
    post_token(idp, None, &form).await
}

#[tokio::test]
async fn a_revoke_ends_the_refresh_tokens_and_the_access_token_it_gave_stays_good() {
    let idp = start().await;
    let (access, refresh_token) = agent_with_refresh(&idp).await;
    let reply = revoke(&idp, SUB, AGENT).await;
    assert_eq!(
        (reply.status, reply.json()),
        (200, json!({"revoked": true}))
    );
    assert_eq!(reply.header("cache-control"), Some("no-store"));
    let refused = refresh(&idp, &refresh_token).await;
    assert_eq!(
        (refused.status, refused.json()["error"].clone()),
        (400, json!("invalid_grant"))
    );
    let keys = jwks(&idp).await;
    assert!(
        check_access(&idp, &keys, &access, NOW, TierMode::Off).is_ok(),
        "a JWT is not recalled: this is why Meldframe keeps its own deny"
    );
}

#[tokio::test]
async fn a_revoke_of_a_code_not_yet_redeemed_ends_the_code() {
    let idp = start().await;
    let attempt = attempt();
    let url = auth_url(
        &idp,
        AGENT,
        AGENT_REDIRECT,
        &["offline_access"],
        &attempt,
        Some(RESOURCE),
    );
    let back = returned(&get_url(&url).await);
    for (sub, client) in [("someone_else", AGENT), (SUB, OTHER)] {
        assert_eq!(
            revoke(&idp, sub, client).await.json(),
            json!({"revoked": false}),
            "a code of another pair is not this pair's"
        );
    }
    assert_eq!(
        revoke(&idp, SUB, AGENT).await.json(),
        json!({"revoked": true})
    );
    let form = [
        ("grant_type", "authorization_code"),
        ("code", &back["code"]),
        ("redirect_uri", AGENT_REDIRECT),
        ("code_verifier", attempt.verifier().expose()),
        ("client_id", AGENT),
    ];
    assert_eq!(post_token(&idp, None, &form).await.status, 400);
}

#[tokio::test]
async fn a_revoke_of_nothing_answers_false_and_touches_nothing_else() {
    let idp = start().await;
    assert_eq!(
        revoke(&idp, SUB, AGENT).await.json(),
        json!({"revoked": false}),
        "no grant at all"
    );
    let (_, refresh_token) = agent_with_refresh(&idp).await;
    assert_eq!(
        revoke(&idp, "someone_else", AGENT).await.json(),
        json!({"revoked": false})
    );
    assert_eq!(
        revoke(&idp, SUB, OTHER).await.json(),
        json!({"revoked": false})
    );
    assert_eq!(
        refresh(&idp, &refresh_token).await.status,
        200,
        "the agent's grant is whole"
    );
    assert_eq!(
        revoke(&idp, SUB, AGENT).await.json(),
        json!({"revoked": true})
    );
    assert_eq!(
        revoke(&idp, SUB, AGENT).await.json(),
        json!({"revoked": false}),
        "once it is gone, false"
    );
}

#[tokio::test]
async fn only_a_client_that_may_revoke_gets_an_answer() {
    let idp = start().await;
    let (_, refresh_token) = agent_with_refresh(&idp).await;
    let body = json!({"user_sub": SUB, "client_id": AGENT}).to_string();
    let json_type = "application/json";
    let no_auth = call(&idp, None, json_type, body.as_bytes()).await;
    let wrong = call(&idp, Some((WEB, "wrong")), json_type, body.as_bytes()).await;
    let unknown = call(&idp, Some(("nobody", SECRET)), json_type, body.as_bytes()).await;
    let public = call(&idp, Some((AGENT, "")), json_type, body.as_bytes()).await;
    assert_eq!(
        [no_auth.status, wrong.status, unknown.status, public.status],
        [401; 4]
    );
    let not_allowed = call(
        &idp,
        Some((OTHER, OTHER_SECRET)),
        json_type,
        body.as_bytes(),
    )
    .await;
    assert_eq!(
        (not_allowed.status, not_allowed.json()["error"].clone()),
        (403, json!("access_denied"))
    );
    assert_eq!(
        refresh(&idp, &refresh_token).await.status,
        200,
        "none of them revoked anything"
    );
}

#[tokio::test]
async fn a_body_that_is_not_the_contract_revokes_nothing() {
    let idp = start().await;
    let (_, refresh_token) = agent_with_refresh(&idp).await;
    let big = format!(
        r#"{{"user_sub":"{SUB}","client_id":"{AGENT}","x":"{}"}}"#,
        "a".repeat(20_000)
    );
    let bodies: Vec<(&str, String)> = vec![
        ("application/json", "not json".to_owned()),
        ("application/json", String::new()),
        ("application/json", format!("[\"{SUB}\",\"{AGENT}\"]")),
        ("application/json", json!({"user_sub": SUB}).to_string()),
        ("application/json", json!({"client_id": AGENT}).to_string()),
        (
            "application/json",
            json!({"user_sub": SUB, "client_id": AGENT, "all": true}).to_string(),
        ),
        (
            "application/json",
            json!({"user_sub": "", "client_id": AGENT}).to_string(),
        ),
        (
            "application/json",
            json!({"user_sub": SUB, "client_id": 7}).to_string(),
        ),
        (
            "application/json",
            json!({"user_sub": null, "client_id": AGENT}).to_string(),
        ),
        // A name twice is no contract, even when the last of the two would be a good pair.
        (
            "application/json",
            format!(r#"{{"user_sub":"x","user_sub":"{SUB}","client_id":"{AGENT}"}}"#),
        ),
        (
            "application/json",
            format!(r#"{{"user_sub":"{SUB}","client_id":"{AGENT}","client_id":"{AGENT}"}}"#),
        ),
        (
            "application/json",
            format!(r#"{{"user_sub":"{SUB}","client_id":"x","client\u005fid":"{AGENT}"}}"#),
        ),
        (
            "application/x-www-form-urlencoded",
            format!("user_sub={SUB}&client_id={AGENT}"),
        ),
        (
            "text/plain",
            json!({"user_sub": SUB, "client_id": AGENT}).to_string(),
        ),
    ];
    for (kind, body) in &bodies {
        let status = call(&idp, Some((WEB, SECRET)), kind, body.as_bytes())
            .await
            .status;
        let want = if *kind == "application/json" {
            400
        } else {
            415
        };
        assert_eq!(status, want, "{kind} {}", &body[..body.len().min(60)]);
    }
    let status = call(
        &idp,
        Some((WEB, SECRET)),
        "application/json",
        big.as_bytes(),
    )
    .await
    .status;
    assert_eq!(status, 413, "a body over 16 KiB");
    let get = request(
        "GET",
        &idp.url("/grants/revoke"),
        &[],
        b"",
        std::time::Duration::from_secs(5),
    )
    .await;
    assert_eq!(get.unwrap().status, 405);
    assert_eq!(
        refresh(&idp, &refresh_token).await.status,
        200,
        "nothing was revoked"
    );
}

#[tokio::test]
async fn the_provider_that_refuses_revokes_nothing_and_says_no() {
    let idp = start().await;
    let (_, refresh_token) = agent_with_refresh(&idp).await;
    idp.control().set(Fault::RevokeRefused, true);
    let reply = revoke(&idp, SUB, AGENT).await;
    assert_eq!(
        (reply.status, reply.json()["error"].clone()),
        (403, json!("access_denied"))
    );
    assert_eq!(refresh(&idp, &refresh_token).await.status, 200);
    idp.control().set(Fault::RevokeRefused, false);
    assert_eq!(
        revoke(&idp, SUB, AGENT).await.json()["revoked"],
        Value::Bool(true)
    );
}

#[tokio::test]
async fn the_provider_that_answers_false_revokes_nothing() {
    let idp = start().await;
    let (_, refresh_token) = agent_with_refresh(&idp).await;
    idp.control().set(Fault::RevokeFalse, true);
    let reply = revoke(&idp, SUB, AGENT).await;
    assert_eq!(
        (reply.status, reply.json()),
        (200, json!({"revoked": false}))
    );
    assert_eq!(
        refresh(&idp, &refresh_token).await.status,
        200,
        "the refresh token is still good"
    );
    idp.control().reset();
    assert_eq!(
        revoke(&idp, SUB, AGENT).await.json()["revoked"],
        Value::Bool(true)
    );
}

#[tokio::test]
async fn the_content_type_of_a_revoke_is_read_as_a_media_type() {
    let idp = start().await;
    let body = json!({"user_sub": "nobody", "client_id": AGENT}).to_string();
    // The body is read: it is a good pair that has nothing to revoke, so the answer is `false`.
    for kind in [
        "application/json",
        "Application/JSON",
        "application/json; charset=utf-8",
        "application/json;charset=UTF-8",
        "application/json ; charset=utf-8",
    ] {
        let reply = call(&idp, Some((WEB, SECRET)), kind, body.as_bytes()).await;
        assert_eq!(reply.status, 200, "{kind}");
        assert_eq!(reply.json()["revoked"], false, "{kind}");
    }
    // Not the media type, or not one that can be told: refused as `415` before the body is read.
    for kind in [
        "application/jsonx",
        "application/json-seq",
        "application/x-json",
        "text/plain; application/json",
        "text/plain;x=application/json",
        "",
    ] {
        let reply = call(&idp, Some((WEB, SECRET)), kind, body.as_bytes()).await;
        assert_eq!(reply.status, 415, "{kind:?}");
    }
    // Two Content-Type headers are two answers to one question.
    let basic = format!(
        "Basic {}",
        base64::engine::general_purpose::STANDARD.encode(format!("{WEB}:{SECRET}"))
    );
    let two = request(
        "POST",
        &idp.url("/grants/revoke"),
        &[
            ("Authorization", basic.as_str()),
            ("Content-Type", "application/json"),
            ("Content-Type", "application/json"),
        ],
        body.as_bytes(),
        std::time::Duration::from_secs(5),
    )
    .await
    .expect("a reply");
    assert_eq!(two.status, 415, "two headers");
}
