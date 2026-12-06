//! `GET /v1/session`: who the page is signed in as, from the session cookie and nothing else.

mod common;

use common::signin::*;
use meldframe_fake_idp::Person;
use meldframe_protocol::SessionInfo;

const SESSION: &str = "/v1/session";

fn info(out: &Out) -> SessionInfo {
    assert_eq!(out.status, 200, "{}", out.body);
    serde_json::from_str(&out.body).expect("the documented shape")
}

fn error_code(out: &Out) -> String {
    let body: serde_json::Value = serde_json::from_str(&out.body).expect("a JSON error");
    body["error"]["code"].as_str().unwrap().to_owned()
}

#[tokio::test]
async fn a_signed_in_browser_is_told_its_workspace_its_actor_and_its_tiers() {
    let w = world().await;
    let mut b = Browser::new();
    assert_eq!(b.sign_in(&w).await.location(), "/");
    let out = b.get(&w, SESSION).await;
    let who = info(&out);
    let principal = w.who(&b.session(&w).unwrap()).await.unwrap();
    let person = principal.as_person().unwrap();
    assert_eq!(who.workspace, person.workspace());
    assert_eq!(who.actor, person.actor());
    assert_eq!(who.tiers, ["read", "change", "delete"]);
    assert_eq!(out.header("content-type"), Some("application/json"));
    assert_eq!(out.header("cache-control"), Some("no-store"));
    assert!(out.set_cookies().is_empty(), "nothing is set or cleared");
}

#[tokio::test]
async fn the_answer_holds_no_cookie_token_subject_or_name() {
    let w = world().await;
    let mut b = Browser::new();
    b.sign_in(&w).await;
    let out = b.get(&w, SESSION).await;
    let cookie = b.session(&w).unwrap();
    for secret in [cookie.as_str(), PERSON, "Person", "token", "email", "@"] {
        assert!(!out.body.contains(secret), "{secret} in {}", out.body);
    }
    let value: serde_json::Value = serde_json::from_str(&out.body).unwrap();
    let mut keys: Vec<_> = value.as_object().unwrap().keys().cloned().collect();
    keys.sort();
    assert_eq!(keys, ["actor", "tiers", "workspace"]);
}

#[tokio::test]
async fn a_browser_with_no_session_is_unauthenticated_and_nothing_is_set() {
    let w = world().await;
    let out = Browser::new().get(&w, SESSION).await;
    assert_eq!(out.status, 401);
    assert_eq!(error_code(&out), "unauthenticated");
    assert_eq!(out.header("cache-control"), Some("no-store"));
    assert!(out.set_cookies().is_empty());
}

#[tokio::test]
async fn a_cookie_that_is_not_a_session_is_unauthenticated_and_is_cleared() {
    let w = world().await;
    let mut b = Browser::new();
    b.jar
        .insert(w.public.session_cookie().to_owned(), "x".repeat(43));
    let out = b.get(&w, SESSION).await;
    assert_eq!(out.status, 401);
    assert_eq!(error_code(&out), "unauthenticated");
    let cleared = out.cookie(w.public.session_cookie()).expect("a Set-Cookie");
    assert!(cleared.contains("Max-Age=0"), "{cleared}");
    assert!(b.session(&w).is_none(), "the browser dropped it");
}

#[tokio::test]
async fn a_bearer_header_is_no_credential_here_and_does_not_replace_the_cookie() {
    let w = world().await;
    let mut a = Browser::new();
    let alone = a.request(
        "GET",
        SESSION,
        &[("authorization", "Bearer abcdefghijklmnop")],
    );
    let out = a.send(&w, alone).await;
    assert_eq!(out.status, 401, "a header and no cookie");
    let mut b = Browser::new();
    b.sign_in(&w).await;
    let both = b.request(
        "GET",
        SESSION,
        &[("authorization", "Bearer abcdefghijklmnop")],
    );
    let out = b.send(&w, both).await;
    assert_eq!(out.status, 200, "the cookie alone decides");
}

#[tokio::test]
async fn a_session_that_ended_is_unauthenticated() {
    let w = world().await;
    let mut b = Browser::new();
    b.sign_in(&w).await;
    assert_eq!(b.get(&w, SESSION).await.status, 200);
    // The POST of the login ends the session of the browser that sends it.
    let mut other = Browser::at("10.0.0.9:1");
    other.jar = b.jar.clone();
    other.post(&w, "/v1/auth/login").await;
    assert_eq!(b.get(&w, SESSION).await.status, 401);
}

#[tokio::test]
async fn a_session_past_its_idle_limit_is_unauthenticated() {
    let w = world().await;
    let mut b = Browser::new();
    b.sign_in(&w).await;
    let idle = w.routes.limits().idle_ms / 1000;
    w.time.advance(idle + 1);
    let out = b.get(&w, SESSION).await;
    assert_eq!(out.status, 401);
    assert_eq!(error_code(&out), "unauthenticated");
}

#[tokio::test]
async fn a_second_person_is_told_their_own_workspace() {
    let w = world().await;
    let mut a = Browser::at("10.0.0.1:1");
    a.sign_in(&w).await;
    w.idp.control().person(Some(Person {
        sub: "gh_person_2".into(),
        name: "Other".into(),
    }));
    let mut b = Browser::at("10.0.0.2:1");
    b.sign_in(&w).await;
    let (first, second) = (
        info(&a.get(&w, SESSION).await),
        info(&b.get(&w, SESSION).await),
    );
    assert_ne!(first.workspace, second.workspace);
    assert_ne!(first.actor, second.actor);
}

#[tokio::test]
async fn a_store_that_cannot_answer_is_unavailable_and_the_cookie_is_kept() {
    let w = world().await;
    let mut b = Browser::new();
    b.sign_in(&w).await;
    let store = w.store.clone();
    let _ = std::thread::spawn(move || {
        let _held = store.lock().unwrap();
        panic!("a thread that held the store panics");
    })
    .join();
    let out = b.get(&w, SESSION).await;
    assert_eq!(out.status, 503, "{}", out.body);
    assert_eq!(error_code(&out), "unavailable");
    let body: serde_json::Value = serde_json::from_str(&out.body).unwrap();
    assert_eq!(body["error"]["retryable"], true);
    assert!(
        out.set_cookies().is_empty(),
        "a good cookie is not thrown away"
    );
    assert!(b.session(&w).is_some());
}

#[tokio::test]
async fn the_route_takes_a_get_only_no_body_and_has_a_limit_of_its_own() {
    let w = world().await;
    let mut b = Browser::new();
    b.sign_in(&w).await;
    for method in ["HEAD", "POST", "PUT", "DELETE"] {
        let req = b.request(method, SESSION, &[("origin", w.public.as_str())]);
        let out = w.send(req).await;
        assert_eq!(out.status, 405, "{method}");
    }
    let req = b.request("GET", SESSION, &[("content-length", "5000")]);
    assert_eq!(w.send(req).await.status, 413);
    // 120 a minute for one address, and the refused calls above did not count.
    let mut c = Browser::at("10.0.4.4:1");
    c.jar = b.jar.clone();
    for n in 0..120 {
        assert_eq!(c.get(&w, SESSION).await.status, 200, "{n}");
    }
    let out = c.get(&w, SESSION).await;
    assert_eq!(out.status, 429);
    assert_eq!(error_code(&out), "rate_limited");
    assert!(out.header("retry-after").is_some());
    let mut d = Browser::at("10.0.4.5:1");
    d.jar = b.jar.clone();
    assert_eq!(d.get(&w, SESSION).await.status, 200, "another address");
}

#[tokio::test]
async fn the_answer_does_not_depend_on_a_cross_site_header() {
    // A GET that reads is no CSRF risk and a page may fetch it from its own origin with any Sec-Fetch-Site value the
    // browser gives; the response is not readable cross-site because the server sends no CORS header.
    let w = world().await;
    let mut b = Browser::new();
    b.sign_in(&w).await;
    let req = b.request("GET", SESSION, &[("origin", "https://evil.example")]);
    let out = b.send(&w, req).await;
    assert_eq!(out.status, 200);
    assert!(out.header("access-control-allow-origin").is_none());
    assert!(out.header("access-control-allow-credentials").is_none());
}
