//! The agent client's side of the fake provider: a sign-in for `offline_access` that returns a refresh token, and the
//! refresh grant, so that a test can tell whether a revoke removed the refresh token at the provider.
#![allow(dead_code)]

use super::{AGENT, NOW, RESOURCE};
use meldframe_fake_idp::{FakeIdp, Reply, request};
use meldframe_oidc::{Attempt, AuthorizeRequest, authorize_url};
use std::collections::HashMap;
use std::time::Duration;

/// The redirect address the fake has registered for the agent client.
pub const AGENT_REDIRECT: &str = "http://127.0.0.1:33418/callback";

/// The agent client signs in at the fake for `offline_access` and `RESOURCE` as the person the fake is scripted to
/// sign in (Ada): the token response, refresh token included.
pub async fn agent_tokens(idp: &FakeIdp) -> serde_json::Value {
    let attempt = Attempt::begin(&std::array::from_fn(|i| (i * 7 + 3) as u8), NOW)
        .expect("entropy the rules accept");
    let scope = ["offline_access", "openid"];
    let authorize = idp.url("/authorize");
    let asked = AuthorizeRequest {
        endpoint: &authorize,
        client_id: AGENT,
        redirect_uri: AGENT_REDIRECT,
        scope: &scope,
    };
    let mut url = authorize_url(&asked, &attempt).expect("an authorization request");
    // An agent does not ask for `openid`: the request builder always does, and the word is taken out.
    url = url.replacen("%20openid", "", 1);
    url.push_str(&format!(
        "&{}",
        serde_urlencoded::to_string([("resource", RESOURCE)]).unwrap()
    ));
    let reply = request("GET", &url, &[], b"", Duration::from_secs(5))
        .await
        .expect("a reply");
    assert_eq!(reply.status, 302, "{}", reply.text());
    let location = reply.header("location").expect("a Location");
    let query = location.split_once('?').expect("a query").1;
    let back: HashMap<String, String> = serde_urlencoded::from_str::<Vec<(String, String)>>(query)
        .unwrap()
        .into_iter()
        .collect();
    let reply = token_post(
        idp,
        &[
            ("grant_type", "authorization_code"),
            ("code", &back["code"]),
            ("redirect_uri", AGENT_REDIRECT),
            ("code_verifier", attempt.verifier().expose()),
            ("client_id", AGENT),
        ],
    )
    .await;
    assert_eq!(reply.status, 200, "{}", reply.text());
    reply.json()
}

/// The refresh grant of the agent client with `token`: the reply of the fake.
pub async fn refresh(idp: &FakeIdp, token: &str) -> Reply {
    token_post(
        idp,
        &[
            ("grant_type", "refresh_token"),
            ("refresh_token", token),
            ("client_id", AGENT),
        ],
    )
    .await
}

async fn token_post(idp: &FakeIdp, form: &[(&str, &str)]) -> Reply {
    let body = serde_urlencoded::to_string(form).unwrap();
    request(
        "POST",
        &idp.url("/token"),
        &[("Content-Type", "application/x-www-form-urlencoded")],
        body.as_bytes(),
        Duration::from_secs(5),
    )
    .await
    .expect("a reply")
}
