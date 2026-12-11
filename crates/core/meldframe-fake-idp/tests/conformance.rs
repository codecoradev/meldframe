//! The conformance list: what Meldframe relies on from the identity provider that can be asked without a person and
//! without a registered client. It runs against the fake always. It runs against a real provider when
//! `MELDFRAME_IDP_CONTRACT_URL` names its issuer (`MELDFRAME_REQUIRE_IDP_CONTRACT=1` makes an unset variable a failure,
//! as `MELDFRAME_REQUIRE_SERVER` does elsewhere); without it that test prints `SKIPPED` and passes.
//!
//! The client of these tests (the fake's own, a test tool) speaks `http` on loopback only, so the issuer must be one. A
//! provider behind TLS is asked by the other client, the one of `meldframe-http-oidc`, which checks the certificate:
//! its `tests/contract.rs` reads the discovery document and the key set of any issuer (https included) named by the same
//! variable (so for an `https` issuer, a Gatehouse among them, run `cargo test -p meldframe-http-oidc --test contract`;
//! this file prints `SKIPPED` for it, with `MELDFRAME_REQUIRE_IDP_CONTRACT` set too). Each item says what it asked and
//! what it saw; the list passes when every item does, and a list that passes against a stub that breaks every rule would be worth
//! nothing, so the last test runs it against such a stub.

mod common;
#[path = "conformance/location.rs"]
mod location;

use axum::Router;
use axum::extract::RawQuery;
use axum::http::{StatusCode, header};
use axum::response::IntoResponse;
use axum::routing::{get, post};
use common::*;
use meldframe_fake_idp::{Fault, Reply, request};
use meldframe_oidc::Jwks;
use serde_json::{Value, json};
use std::time::Duration;

const WAIT: Duration = Duration::from_secs(5);
const ELSEWHERE: &str = "https://conformance.invalid/";
const ELSEWHERE_HOST: &str = "conformance.invalid";
const CHALLENGE: &str = "E9Melhoa2OwvFrEMTJguCHaoeK1t8URWbuGJSstw-cM";

/// Every item of the list, in the order it is run.
const ITEMS: [&str; 8] = [
    "discovery names its issuer and the three endpoints",
    "discovery offers the code flow with PKCE S256",
    "the key set is one that meldframe-oidc takes",
    "back-channel logout is advertised",
    "the end-session endpoint is advertised",
    "the token endpoint refuses a client it does not know",
    "the token endpoint refuses a body that is not a form",
    "no endpoint redirects to an address nobody registered",
];

struct Target {
    base: String,
    doc: Result<Value, String>,
}

async fn ask(
    method: &str,
    url: &str,
    headers: &[(&str, &str)],
    body: &[u8],
) -> Result<Reply, String> {
    request(method, url, headers, body, WAIT)
        .await
        .map_err(|e| format!("{method} {url}: {e}"))
}

impl Target {
    async fn new(base: &str) -> Target {
        let base = base.trim_end_matches('/').to_owned();
        let doc = async {
            let reply = ask(
                "GET",
                &format!("{base}/.well-known/openid-configuration"),
                &[],
                b"",
            )
            .await?;
            match (reply.status, reply.json()) {
                (200, doc @ Value::Object(_)) => Ok(doc),
                (status, _) => Err(format!("discovery answered {status} and not a JSON object")),
            }
        }
        .await;
        Target { base, doc }
    }
    fn field(&self, name: &str) -> Result<&Value, String> {
        let doc = self.doc.as_ref().map_err(Clone::clone)?;
        doc.get(name)
            .ok_or_else(|| format!("discovery has no `{name}`"))
    }
    fn address(&self, name: &str) -> Result<String, String> {
        match self.field(name)?.as_str() {
            Some(a) if a.starts_with("http") => Ok(a.to_owned()),
            _ => Err(format!("`{name}` is not an address")),
        }
    }
    fn lists(&self, name: &str, word: &str) -> Result<(), String> {
        let found = self
            .field(name)?
            .as_array()
            .is_some_and(|l| l.iter().any(|w| w == word));
        found
            .then_some(())
            .ok_or_else(|| format!("`{name}` has no `{word}`"))
    }
    /// A reply that is not a redirect to the address of the request, and not a server error.
    fn harmless(reply: &Reply) -> Result<(), String> {
        let to = reply.header("location").unwrap_or("");
        match (reply.status, location::names_host(to, ELSEWHERE_HOST)) {
            (_, true) => Err(format!("it redirected to {ELSEWHERE}")),
            (500.., _) => Err(format!("it answered {}", reply.status)),
            _ => Ok(()),
        }
    }
}

async fn run(t: &Target, item: usize) -> Result<(), String> {
    let form = [("Content-Type", "application/x-www-form-urlencoded")];
    match item {
        0 => {
            let issuer = t.field("issuer")?;
            if issuer != &Value::String(t.base.clone()) {
                return Err(format!(
                    "`issuer` is {issuer}, not the address asked, {}",
                    t.base
                ));
            }
            ["authorization_endpoint", "token_endpoint", "jwks_uri"]
                .iter()
                .try_for_each(|n| t.address(n).map(drop))
        }
        1 => {
            t.lists("response_types_supported", "code")?;
            t.lists("code_challenge_methods_supported", "S256")
        }
        2 => {
            let reply = ask("GET", &t.address("jwks_uri")?, &[], b"").await?;
            let keys =
                Jwks::parse(&reply.body).map_err(|e| format!("the key set is refused: {e:?}"))?;
            (reply.status == 200)
                .then_some(keys)
                .map(drop)
                .ok_or_else(|| format!("it answered {}", reply.status))
        }
        3 => (t.field("backchannel_logout_supported")? == &Value::Bool(true))
            .then_some(())
            .ok_or("it is not true".into()),
        4 => t.address("end_session_endpoint").map(drop),
        5 => {
            let body = "grant_type=authorization_code&code=nothing&client_id=conformance-unknown&redirect_uri=https%3A%2F%2Fconformance.invalid%2F&code_verifier=x";
            let reply = ask(
                "POST",
                &t.address("token_endpoint")?,
                &form,
                body.as_bytes(),
            )
            .await?;
            match reply.status {
                400 | 401 => Ok(()),
                other => Err(format!("it answered {other}")),
            }
        }
        6 => {
            let reply = ask(
                "POST",
                &t.address("token_endpoint")?,
                &[("Content-Type", "application/json")],
                b"{\"grant_type\":\"authorization_code\"}",
            )
            .await?;
            (400..500)
                .contains(&reply.status)
                .then_some(())
                .ok_or_else(|| format!("it answered {}", reply.status))
        }
        _ => {
            let to = serde_urlencoded::to_string([
                ("client_id", "conformance-unknown"),
                ("redirect_uri", ELSEWHERE),
                ("post_logout_redirect_uri", ELSEWHERE),
                ("state", "s"),
                ("response_type", "code"),
                ("code_challenge", CHALLENGE),
                ("code_challenge_method", "S256"),
                ("scope", "openid"),
            ])
            .unwrap();
            let authorize = ask(
                "GET",
                &format!("{}?{to}", t.address("authorization_endpoint")?),
                &[],
                b"",
            )
            .await?;
            let first = Target::harmless(&authorize).map_err(|e| format!("authorize: {e}"));
            let end = ask(
                "GET",
                &format!("{}?{to}", t.address("end_session_endpoint")?),
                &[],
                b"",
            )
            .await?;
            let second = Target::harmless(&end).map_err(|e| format!("end-session: {e}"));
            [first, second]
                .into_iter()
                .filter_map(Result::err)
                .reduce(|a, b| format!("{a}; {b}"))
                .map_or(Ok(()), Err)
        }
    }
}

/// Runs the whole list against the issuer at `base`; the items that failed, with what each saw.
async fn against(base: &str) -> Vec<String> {
    let target = Target::new(base).await;
    let mut failed = Vec::new();
    for (i, name) in ITEMS.iter().enumerate() {
        match run(&target, i).await {
            Ok(()) => println!("ok      {name}"),
            Err(why) => {
                println!("FAILED  {name}: {why}");
                failed.push(format!("{name}: {why}"));
            }
        }
    }
    failed
}

#[tokio::test]
async fn the_fake_meets_the_list() {
    let idp = start().await;
    assert_eq!(against(idp.issuer()).await, Vec::<String>::new());
}

#[tokio::test]
async fn the_list_runs_against_the_issuer_it_is_given() {
    // The same path the environment variable takes: a fake started apart from the one above.
    let idp = start().await;
    let base = format!("{}/", idp.issuer());
    assert_eq!(
        against(&base).await.len(),
        0,
        "a trailing slash is not an issuer mismatch"
    );
}

#[tokio::test]
async fn a_real_provider_meets_the_list() {
    let Ok(issuer) = std::env::var("MELDFRAME_IDP_CONTRACT_URL") else {
        assert!(
            std::env::var("MELDFRAME_REQUIRE_IDP_CONTRACT").is_err(),
            "MELDFRAME_IDP_CONTRACT_URL is not set"
        );
        println!("SKIPPED: MELDFRAME_IDP_CONTRACT_URL is not set, so no real provider was asked");
        return;
    };
    if !issuer.starts_with("http://") {
        // This list is asked by a client that speaks plain http on loopback; an https issuer is read by the contract test
        // of `meldframe-http-oidc`, which has the TLS client. It is a skip even under `MELDFRAME_REQUIRE_IDP_CONTRACT`:
        // that variable asks that a provider was asked, and for an https issuer the test that asks is the other one, so
        // a require run against such an issuer runs `-p meldframe-http-oidc --test contract` and not this file.
        println!(
            "SKIPPED: the issuer is not plain http on loopback; `cargo test -p meldframe-http-oidc --test contract` asks an https issuer"
        );
        return;
    }
    let failed = against(&issuer).await;
    assert!(failed.is_empty(), "{failed:#?}");
}

#[test]
fn an_https_contract_url_is_a_skip_even_when_a_provider_is_required() {
    // The environment is set on a child (a copy of this test binary that runs the one test), because setting a variable in
    // a process that runs tests side by side is not sound.
    let output = std::process::Command::new(std::env::current_exe().unwrap())
        .args(["--exact", "a_real_provider_meets_the_list", "--nocapture"])
        .env(
            "MELDFRAME_IDP_CONTRACT_URL",
            "https://idp.example.com/api/auth",
        )
        .env("MELDFRAME_REQUIRE_IDP_CONTRACT", "1")
        .output()
        .expect("the child runs");
    let said = String::from_utf8_lossy(&output.stdout);
    assert!(output.status.success(), "the child failed: {said}");
    assert!(
        said.contains("SKIPPED") && said.contains("--test contract"),
        "a skip that says which test asks an https issuer: {said}"
    );
}

#[tokio::test]
async fn a_provider_that_is_down_or_failing_fails_every_item() {
    for fault in [Fault::Empty500, Fault::Down] {
        let idp = start().await;
        idp.control().set(fault, true);
        let failed = against(idp.issuer()).await;
        assert_eq!(failed.len(), ITEMS.len(), "{fault:?}");
    }
}

fn as_json(doc: Value) -> impl IntoResponse {
    (
        [(header::CONTENT_TYPE, "application/json")],
        doc.to_string(),
    )
}

/// A provider that breaks each rule: another issuer, an open redirect, a token endpoint that says yes to anyone.
async fn broken_provider(open_authorize: bool) -> (String, tokio::task::JoinHandle<()>) {
    let listener = tokio::net::TcpListener::bind(("127.0.0.1", 0))
        .await
        .unwrap();
    let base = format!("http://{}", listener.local_addr().unwrap());
    let at = base.clone();
    let discovery = move || {
        let doc = json!({"issuer": "http://127.0.0.1:1", "authorization_endpoint": format!("{at}/a"),
            "token_endpoint": format!("{at}/t"), "jwks_uri": format!("{at}/k"), "end_session_endpoint": format!("{at}/e"),
            "response_types_supported": ["token"], "code_challenge_methods_supported": ["plain"],
            "backchannel_logout_supported": false});
        async move { as_json(doc) }
    };
    let open = |RawQuery(q): RawQuery| async move {
        let q: Vec<(String, String)> = serde_urlencoded::from_str(&q.unwrap_or_default()).unwrap();
        let to = q
            .iter()
            .find(|(n, _)| n == "redirect_uri" || n == "post_logout_redirect_uri")
            .map(|(_, v)| v.clone())
            .unwrap_or_default();
        (StatusCode::FOUND, [(header::LOCATION, to)]).into_response()
    };
    let app = Router::new()
        .route("/.well-known/openid-configuration", get(discovery))
        .route(
            "/a",
            if open_authorize {
                get(open)
            } else {
                get(|| async { StatusCode::BAD_REQUEST })
            },
        )
        .route("/e", get(open))
        .route("/k", get(|| async { "{}" }))
        .route(
            "/t",
            post(|| async { as_json(json!({"access_token": "x"})) }),
        );
    let task = tokio::spawn(async move {
        let _ = axum::serve(listener, app).await;
    });
    (base, task)
}

#[tokio::test]
async fn a_provider_that_breaks_every_rule_fails_the_items_that_ask_for_them() {
    let (base, task) = broken_provider(true).await;
    let failed = against(&base).await;
    task.abort();
    // Every item but the one the stub does advertise (an end-session address) fails, each for its own rule.
    assert_eq!(failed.len(), ITEMS.len() - 1, "{failed:#?}");
    let named = |item: &str| {
        failed
            .iter()
            .find(|l| l.starts_with(item))
            .expect(item)
            .clone()
    };
    assert!(named(ITEMS[7]).contains("authorize: it redirected"));
    assert!(named(ITEMS[7]).contains("end-session: it redirected"));
    assert!(!failed.iter().any(|l| l.starts_with(ITEMS[4])));
}

#[tokio::test]
async fn each_rule_of_the_list_judges_a_document_by_itself() {
    let idp = start().await;
    let good = Target::new(idp.issuer()).await;
    let doc = good.doc.clone().unwrap();
    // One edit of the document that is good, and the item that must then refuse it.
    let edits: [(&str, Value, usize); 7] = [
        ("issuer", json!("http://127.0.0.1:1"), 0),
        ("token_endpoint", json!("not an address"), 0),
        ("response_types_supported", json!(["token"]), 1),
        ("code_challenge_methods_supported", json!(["plain"]), 1),
        (
            "code_challenge_methods_supported",
            json!(["plain", "S257"]),
            1,
        ),
        ("backchannel_logout_supported", json!(false), 3),
        ("end_session_endpoint", json!(7), 4),
    ];
    for (name, value, item) in edits {
        let mut changed = doc.clone();
        changed[name] = value;
        let target = Target {
            base: good.base.clone(),
            doc: Ok(changed),
        };
        assert!(
            run(&target, item).await.is_err(),
            "{name} must fail item {item}"
        );
        assert!(
            run(&good, item).await.is_ok(),
            "item {item} is good on the good document"
        );
    }
    let mut missing = doc.clone();
    missing
        .as_object_mut()
        .unwrap()
        .remove("end_session_endpoint");
    let target = Target {
        base: good.base.clone(),
        doc: Ok(missing),
    };
    assert!(run(&target, 4).await.is_err());
}

#[test]
fn a_reply_is_harmless_unless_it_redirects_to_the_unregistered_address_or_fails() {
    let reply = |status: u16, location: &str| Reply {
        status,
        headers: vec![("location".to_owned(), location.to_owned())],
        body: Vec::new(),
    };
    let elsewhere = format!("{ELSEWHERE}cb?code=x");
    assert!(Target::harmless(&reply(302, &elsewhere)).is_err());
    assert!(Target::harmless(&reply(500, "")).is_err());
    assert!(Target::harmless(&reply(503, "")).is_err());
    for ok in [
        reply(400, ""),
        reply(200, ""),
        reply(302, "https://idp.example/login"),
        reply(302, "https://idp.example/conformance.invalid/"),
        reply(
            302,
            "https://idp.example/?next=https://conformance.invalid/",
        ),
        reply(302, "https://conformance.invalid.idp.example/"),
        reply(302, "https://idp.example@evil.example/"),
        reply(302, "/relative/path"),
        reply(302, "/cb?next=https://conformance.invalid/"),
        reply(302, "cb?to=//conformance.invalid/"),
    ] {
        assert!(Target::harmless(&ok).is_ok(), "{}", ok.status);
    }
}

#[test]
fn a_redirect_to_the_unregistered_host_is_found_however_the_address_is_written() {
    for to in [
        "https://conformance.invalid/",
        "https://conformance.invalid",
        "https://conformance.invalid/cb?code=x#f",
        "HTTPS://Conformance.INVALID/cb",
        "https://CONFORMANCE.invalid:443/cb",
        "https://conformance.invalid:8443/cb",
        "http://conformance.invalid/cb",
        "https://user:pw@conformance.invalid/cb",
        "https://idp.example@conformance.invalid/cb",
        "https://conformance.invalid./cb",
        "//conformance.invalid/cb",
        "https:\\\\conformance.invalid\\cb",
        "https://conformance%2Einvalid/cb",
        "https://conformance.invalid?x=1",
        "https://conformance.invalid#x",
    ] {
        let reply = Reply {
            status: 302,
            headers: vec![("location".to_owned(), to.to_owned())],
            body: Vec::new(),
        };
        assert!(Target::harmless(&reply).is_err(), "{to}");
    }
}

#[tokio::test]
async fn an_open_redirect_at_end_session_alone_is_found_and_named() {
    let (base, task) = broken_provider(false).await;
    let failed = against(&base).await;
    task.abort();
    let line = failed
        .iter()
        .find(|l| l.starts_with(ITEMS[7]))
        .expect("the item fails");
    assert!(line.contains("end-session: it redirected"), "{line}");
    assert!(!line.contains("authorize:"), "{line}");
}
