//! A fake with a web client and an agent client, a consumer's view of it (the key set fetched and parsed, the rules of
//! `meldframe-oidc` applied) and the steps of a login.
#![allow(dead_code)]

pub mod receiver;

use base64::Engine as _;
use meldframe_fake_idp::{Client, Clock, FakeIdp, Reply, Settings, request};
use meldframe_oidc::{
    AccessRules, AccessToken, Attempt, AuthorizeRequest, IdToken, IdTokenRules, Jwks, Redeemed,
    Resource, Returned, TierMode, authorize_url, verify_access_token, verify_id_token,
};
use serde_json::Value;
use std::collections::HashMap;
use std::time::Duration;

/// The fake's clock, and the consumer's.
pub const NOW: u64 = 1_800_000_000;
pub const WEB: &str = "mf_web_client";
pub const SECRET: &str = "a-secret-of-the-test-web-client";
pub const WEB_REDIRECT: &str = "https://meldframe.example/v1/auth/callback";
pub const AGENT: &str = "agent_client";
pub const AGENT_REDIRECT: &str = "http://127.0.0.1:33418/callback";
pub const RESOURCE: &str = "http://127.0.0.1:8080/mcp";
/// A confidential client that is not allowed to revoke grants, and the address the web client may be sent to after a
/// sign-out.
pub const OTHER: &str = "mf_other_client";
pub const OTHER_SECRET: &str = "a-secret-of-the-other-client";
pub const SIGNED_OUT: &str = "https://meldframe.example/signed-out";
const WAIT: Duration = Duration::from_secs(5);

pub async fn start() -> FakeIdp {
    start_with(None).await
}

/// The fake with the web client's back-channel logout address set to `logout_uri`, when there is one.
pub async fn start_with(logout_uri: Option<&str>) -> FakeIdp {
    let mut web = Client::confidential(WEB, SECRET)
        .redirect(WEB_REDIRECT)
        .post_logout_redirect(SIGNED_OUT)
        .may_revoke_grants();
    if let Some(uri) = logout_uri {
        web = web.backchannel_logout(uri);
    }
    let mut settings = Settings::new(vec![
        web,
        Client::confidential(OTHER, OTHER_SECRET).redirect(WEB_REDIRECT),
        Client::public(AGENT).redirect(AGENT_REDIRECT),
    ]);
    settings.clock = Clock::fixed(NOW);
    FakeIdp::start(settings)
        .await
        .expect("the fake starts on loopback")
}

pub async fn get(idp: &FakeIdp, path: &str) -> Reply {
    request("GET", &idp.url(path), &[], b"", WAIT)
        .await
        .expect("a reply")
}

pub async fn get_url(url: &str) -> Reply {
    request("GET", url, &[], b"", WAIT).await.expect("a reply")
}

pub async fn jwks(idp: &FakeIdp) -> Jwks {
    let reply = get(idp, "/jwks.json").await;
    assert_eq!(reply.status, 200);
    Jwks::parse(&reply.body).expect("a key set that meldframe-oidc takes")
}

/// A form POST to the token endpoint, authenticated as the web client with `Authorization: Basic` unless `auth` says
/// otherwise.
pub async fn post_token(idp: &FakeIdp, auth: Option<(&str, &str)>, form: &[(&str, &str)]) -> Reply {
    let body = serde_urlencoded::to_string(form).unwrap();
    let basic = auth.map(|(id, secret)| {
        format!(
            "Basic {}",
            base64::engine::general_purpose::STANDARD.encode(format!("{id}:{secret}"))
        )
    });
    let mut headers = vec![("Content-Type", "application/x-www-form-urlencoded")];
    if let Some(basic) = &basic {
        headers.push(("Authorization", basic));
    }
    request("POST", &idp.url("/token"), &headers, body.as_bytes(), WAIT)
        .await
        .expect("a reply")
}

/// What the browser is sent back with: the parameters of the `Location` of a `302`.
pub fn returned(reply: &Reply) -> HashMap<String, String> {
    assert_eq!(reply.status, 302, "a redirect, got {}", reply.text());
    let location = reply.header("location").expect("a Location");
    let query = location.split_once('?').expect("a query").1;
    serde_urlencoded::from_str::<Vec<(String, String)>>(query)
        .unwrap()
        .into_iter()
        .collect()
}

pub fn attempt() -> Attempt {
    Attempt::begin(&std::array::from_fn(|i| (i * 3 + 1) as u8), NOW).expect("distinct bytes")
}

/// The authorization URL the consumer builds with `meldframe-oidc` for the web client, `resource` added when given.
/// `meldframe-oidc` asks for `openid` always; a client that does not (an agent) is made by taking the word out.
pub fn auth_url(
    idp: &FakeIdp,
    client: &str,
    redirect: &str,
    scope: &[&str],
    attempt: &Attempt,
    resource: Option<&str>,
) -> String {
    let with_openid = [scope, &["openid"]].concat();
    let asked = if scope.contains(&"openid") {
        scope
    } else {
        &with_openid
    };
    let request = AuthorizeRequest {
        endpoint: &idp.url("/authorize"),
        client_id: client,
        redirect_uri: redirect,
        scope: asked,
    };
    let mut url = authorize_url(&request, attempt).expect("a good authorization request");
    if !scope.contains(&"openid") {
        url = url.replacen("%20openid", "", 1);
    }
    if let Some(resource) = resource {
        url.push_str(&format!(
            "&{}",
            serde_urlencoded::to_string([("resource", resource)]).unwrap()
        ));
    }
    url
}

/// One whole login of the web client: the browser is sent to the fake and back, and the code is exchanged. The token
/// response is returned with the attempt's `Redeemed` and the response's parameters.
pub struct Login {
    pub redeemed: Redeemed,
    pub back: HashMap<String, String>,
    pub tokens: Value,
}

pub async fn web_login(idp: &FakeIdp) -> Login {
    let attempt = attempt();
    let url = auth_url(
        idp,
        WEB,
        WEB_REDIRECT,
        &["openid", "profile"],
        &attempt,
        None,
    );
    let back = returned(&get_url(&url).await);
    let verifier = attempt.verifier().expose().to_owned();
    let redeemed = attempt
        .finish(
            Returned {
                state: &back["state"],
                iss: back.get("iss").map(String::as_str),
            },
            idp.issuer(),
            NOW,
        )
        .expect("the response of the fake is for this attempt");
    let reply = post_token(
        idp,
        Some((WEB, SECRET)),
        &[
            ("grant_type", "authorization_code"),
            ("code", &back["code"]),
            ("redirect_uri", WEB_REDIRECT),
            ("code_verifier", &verifier),
        ],
    )
    .await;
    assert_eq!(reply.status, 200, "{}", reply.text());
    Login {
        redeemed,
        back,
        tokens: reply.json(),
    }
}

/// One login of the public agent client for `RESOURCE`: the token response and the attempt's verifier.
pub async fn agent_login(idp: &FakeIdp, scope: &[&str]) -> Value {
    let attempt = attempt();
    let url = auth_url(idp, AGENT, AGENT_REDIRECT, scope, &attempt, Some(RESOURCE));
    let back = returned(&get_url(&url).await);
    let reply = post_token(
        idp,
        None,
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

pub fn text(value: &Value, name: &str) -> String {
    value[name]
        .as_str()
        .unwrap_or_else(|| panic!("{name} in {value}"))
        .to_owned()
}

/// The consumer's whole check of an access token for `RESOURCE` from the fake, at `now`.
pub fn check_access(
    idp: &FakeIdp,
    jwks: &Jwks,
    token: &str,
    now: u64,
    mode: TierMode,
) -> Result<AccessToken, meldframe_oidc::AccessError> {
    let resource = Resource::new(RESOURCE).unwrap();
    let rules = AccessRules::new(idp.issuer(), &resource, now, mode).unwrap();
    verify_access_token(token, jwks, &rules)
}

/// The consumer's whole check of the ID token of a login of the web client, at `now`.
pub fn check_id(
    idp: &FakeIdp,
    jwks: &Jwks,
    token: &str,
    redeemed: &Redeemed,
    now: u64,
) -> Result<IdToken, meldframe_oidc::IdTokenError> {
    let rules = IdTokenRules::new(idp.issuer(), WEB, now, 3600).unwrap();
    verify_id_token(token, jwks, redeemed, &rules)
}

/// The claims of a token, read without any check (a test reads what the fake wrote).
pub fn payload(token: &str) -> Value {
    let part = token.split('.').nth(1).expect("a JWT has a payload");
    let bytes = base64::engine::general_purpose::URL_SAFE_NO_PAD
        .decode(part)
        .unwrap();
    serde_json::from_slice(&bytes).unwrap()
}

/// The header of a token, read without any check.
pub fn header(token: &str) -> Value {
    let part = token.split('.').next().unwrap();
    let bytes = base64::engine::general_purpose::URL_SAFE_NO_PAD
        .decode(part)
        .unwrap();
    serde_json::from_slice(&bytes).unwrap()
}
