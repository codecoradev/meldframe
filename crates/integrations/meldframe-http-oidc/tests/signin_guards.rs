//! The edges of the sign-in routes: the cookies and the headers, the `Origin` rule of the `POST`, the rate limits, the
//! bounds, a source of randomness that fails, what the routes will not say, and the checks when they are made.

mod common;

use common::signin::*;
use common::{NOW, client};
use meldframe_http_oidc::{ConfigError, SignInConfig, SignInRoutes};
use meldframe_identity::{MemoryIdentity, SignupPolicy};
use std::sync::{Arc, Mutex};

fn is_base64url(text: &str) -> bool {
    text.bytes()
        .all(|b| b.is_ascii_alphanumeric() || b == b'-' || b == b'_')
}

#[tokio::test]
async fn the_two_cookies_have_the_attributes_of_the_adr_on_an_https_origin() {
    let w = world().await;
    let mut b = Browser::new();
    let url = b.begin(&w, LOGIN).await;
    let started = b.cookie(w.public.login_cookie()).unwrap().to_owned();
    assert_eq!(w.public.login_cookie(), "__Host-mf_login");
    assert_eq!(started.len(), 43);
    assert!(is_base64url(&started));
    let back = w.authorize(&url).await;
    let out = b.get(&w, &back).await;
    let session = out.cookie("__Host-mf_sid").expect("a session cookie");
    let value = b.cookie("__Host-mf_sid").unwrap();
    assert_eq!(value.len(), 43);
    assert!(is_base64url(value));
    assert_eq!(
        session,
        format!("__Host-mf_sid={value}; Secure; HttpOnly; SameSite=Lax; Path=/; Max-Age=86400")
    );
    assert_eq!(
        out.cookie("__Host-mf_login").unwrap(),
        "__Host-mf_login=; Secure; HttpOnly; SameSite=Lax; Path=/; Max-Age=0"
    );
    for line in out.set_cookies() {
        assert!(!line.contains("Domain"), "{line}");
    }
    // The login cookie of the start has the life of an attempt.
    let begun = w.send(Browser::new().request("GET", LOGIN, &[])).await;
    assert!(
        begun
            .cookie("__Host-mf_login")
            .unwrap()
            .ends_with("; Secure; HttpOnly; SameSite=Lax; Path=/; Max-Age=600")
    );
}

#[tokio::test]
async fn a_plain_loopback_origin_has_the_plain_names_and_no_secure_attribute() {
    let w = start(Setup::open().public("http://127.0.0.1:8080")).await;
    let mut b = Browser::new();
    let out = b.sign_in(&w).await;
    assert_eq!(out.location(), "/");
    let value = b.cookie("mf_sid").expect("the plain name").to_owned();
    assert_eq!(
        out.cookie("mf_sid").unwrap(),
        format!("mf_sid={value}; HttpOnly; SameSite=Lax; Path=/; Max-Age=86400")
    );
    assert!(w.who(&value).await.is_some());
    for line in out.set_cookies() {
        assert!(!line.contains("Secure"), "{line}");
    }
}

#[tokio::test]
async fn the_session_cookie_lives_as_long_as_the_absolute_limit_the_routes_were_given() {
    let w = start(Setup::open().config(|c| {
        c.limits = meldframe_auth::SessionLimits {
            idle_ms: 60_000,
            absolute_ms: 3_600_000,
        }
    }))
    .await;
    let mut b = Browser::new();
    let out = b.sign_in(&w).await;
    assert!(
        out.cookie("__Host-mf_sid")
            .unwrap()
            .ends_with("Max-Age=3600")
    );
}

#[tokio::test]
async fn every_answer_says_no_store_and_a_redirect_says_no_referrer() {
    let w = world().await;
    let mut b = Browser::new();
    let url = b.begin(&w, LOGIN).await;
    let back = w.authorize(&url).await;
    let ok = b.get(&w, &back).await;
    let refused = Browser::at("10.0.0.2:1").get(&w, &back).await;
    let method = {
        let req = Browser::new().request("DELETE", LOGIN, &[]);
        w.send(req).await
    };
    let unknown = {
        let req = Browser::new().request("GET", "/v1/auth/other", &[]);
        w.send(req).await
    };
    let limited = {
        let mut one = Browser::at("10.0.0.3:1");
        let mut last = None;
        for _ in 0..21 {
            last = Some(one.get(&w, CALLBACK).await);
        }
        last.unwrap()
    };
    for (name, out) in [
        ("ok", &ok),
        ("refused", &refused),
        ("method", &method),
        ("unknown", &unknown),
        ("limited", &limited),
    ] {
        assert_eq!(out.header("cache-control"), Some("no-store"), "{name}");
    }
    for (name, out) in [("ok", &ok), ("refused", &refused)] {
        assert_eq!(out.header("referrer-policy"), Some("no-referrer"), "{name}");
    }
    assert_eq!(method.status, 405);
    assert_eq!(unknown.status, 404);
}

#[tokio::test]
async fn a_refused_sign_in_says_a_code_and_nothing_the_provider_or_the_person_said() {
    let w = world().await;
    let mut b = Browser::new();
    let out = b.sign_in(&w).await;
    assert_eq!(out.location(), "/");
    for banned in [
        PERSON,
        "Test Person",
        "code=",
        "state=",
        "nonce",
        "id_token",
    ] {
        assert!(
            !out.location().contains(banned) && !out.body.contains(banned),
            "{banned}"
        );
    }
    let closed = start(Setup::new(SignupPolicy::Allowlist)).await;
    let out = Browser::new().sign_in(&closed).await;
    assert_eq!(out.location(), "/?login_error=signup_closed");
    assert!(out.body.is_empty());
}

#[tokio::test]
async fn nothing_of_a_sign_in_is_in_a_debug_output_or_the_log_of_a_good_one() {
    let w = world().await;
    let mut b = Browser::new();
    b.sign_in(&w).await;
    let session = b.session(&w).unwrap();
    let allowed = {
        let subject = meldframe_identity::Subject::new(w.idp.issuer(), PERSON).unwrap();
        let store = w.store.lock().unwrap();
        store.is_allowed(&subject)
    };
    let who = w.who(&session).await;
    let all = format!(
        "{:?} {:?} {:?} {:?} {:?} {:?}",
        w.routes,
        w.routes.authenticator(),
        w.log.events(),
        w.client,
        allowed,
        who,
    );
    for banned in [session.as_str(), PERSON, "Test Person", common::SECRET, "@"] {
        assert!(!all.contains(banned), "{banned} is in {all}");
    }
}

use meldframe_identity::IdentityStore;

const FROM: &[(&str, &str)] = &[];

/// A `POST` of the login from an address of its own, so that the rate limit is not what answers.
async fn post(w: &World, headers: &[(&str, &str)]) -> Out {
    static NEXT: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(1);
    let n = NEXT.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
    let req =
        Browser::at(&format!("10.1.{}.{}:1", n / 250, n % 250)).request("POST", LOGIN, headers);
    w.send(req).await
}

#[tokio::test]
async fn a_post_must_come_from_the_page_of_this_server() {
    let w = world().await;
    let here = w.public.as_str().to_owned();
    for (what, headers) in [
        ("no origin and no fetch metadata", FROM),
        ("another origin", &[("origin", "https://evil.example")][..]),
        (
            "a trailing slash",
            &[("origin", "https://meldframe.example/")],
        ),
        ("another scheme", &[("origin", "http://meldframe.example")]),
        (
            "another port",
            &[("origin", "https://meldframe.example:8443")],
        ),
        ("null", &[("origin", "null")]),
        ("empty", &[("origin", "")]),
        ("cross-site", &[("sec-fetch-site", "cross-site")]),
        ("same-site", &[("sec-fetch-site", "same-site")]),
        ("none", &[("sec-fetch-site", "none")]),
        (
            "an origin that is ours and one that is not",
            &[
                ("origin", "https://meldframe.example"),
                ("origin", "https://evil.example"),
            ],
        ),
        (
            "two copies of ours",
            &[
                ("origin", "https://meldframe.example"),
                ("origin", "https://meldframe.example"),
            ],
        ),
    ] {
        let out = post(&w, headers).await;
        assert_eq!(out.status, 403, "{what}");
        assert!(out.body.contains("origin_not_allowed"), "{what}");
        assert!(out.set_cookies().is_empty(), "{what}");
    }
    // An origin that is ours decides, whatever the fetch metadata says (the rule is `meldframe-auth`'s).
    assert_eq!(post(&w, &[("origin", &here)]).await.status, 303);
    assert_eq!(
        post(&w, &[("sec-fetch-site", "same-origin")]).await.status,
        303
    );
}

#[tokio::test]
async fn a_refused_post_leaves_the_session_alone_and_an_accepted_one_ends_it() {
    let w = world().await;
    let mut b = Browser::new();
    b.sign_in(&w).await;
    let session = b.session(&w).unwrap();
    let out = {
        let req = b.request("POST", LOGIN, &[("origin", "https://evil.example")]);
        b.send(&w, req).await
    };
    assert_eq!(out.status, 403);
    assert!(
        w.who(&session).await.is_some(),
        "a cross-site POST ended nothing"
    );
    let out = b.post(&w, LOGIN).await;
    assert_eq!(out.status, 303);
    assert!(
        out.location().starts_with(w.idp.issuer()),
        "on to the provider"
    );
    assert!(w.who(&session).await.is_none(), "the old session ended");
    assert!(b.session(&w).is_none(), "and its cookie was cleared");
    assert!(
        out.cookie("__Host-mf_sid").unwrap().contains("Max-Age=0"),
        "{:?}",
        out.set_cookies()
    );
    assert!(
        b.cookie(w.public.login_cookie()).is_some(),
        "a new login began"
    );
}

#[tokio::test]
async fn a_get_of_the_login_needs_no_origin_and_ends_nothing() {
    let w = world().await;
    let mut b = Browser::new();
    b.sign_in(&w).await;
    let session = b.session(&w).unwrap();
    let req = b.request("GET", LOGIN, &[("sec-fetch-site", "cross-site")]);
    let out = b.send(&w, req).await;
    assert_eq!(out.status, 303);
    assert!(w.who(&session).await.is_some());
    assert!(out.cookie("__Host-mf_sid").is_none());
}

#[tokio::test]
async fn a_client_address_may_begin_ten_logins_a_minute_and_each_address_has_its_own() {
    let w = start(Setup::open().config(|c| c.attempts_per_address = 1000)).await;
    let mut b = Browser::new();
    for n in 0..10 {
        assert_eq!(b.get(&w, LOGIN).await.status, 303, "{n}");
    }
    let out = b.get(&w, LOGIN).await;
    assert_eq!(out.status, 429);
    assert_eq!(out.header("retry-after"), Some("60"));
    assert!(
        out.body.contains("\"code\":\"rate_limited\"") && out.body.contains("\"retryable\":true")
    );
    assert_eq!(Browser::at("10.9.9.9:1").get(&w, LOGIN).await.status, 303);
    w.time.advance(61);
    assert_eq!(b.get(&w, LOGIN).await.status, 303);
}

#[tokio::test]
async fn a_client_address_may_have_a_few_logins_in_the_life_of_an_attempt() {
    let w = start(Setup::open().config(|c| {
        c.attempts_per_address = 3;
        c.login_per_minute = 1000;
    }))
    .await;
    let mut b = Browser::new();
    for _ in 0..3 {
        assert_eq!(b.get(&w, LOGIN).await.status, 303);
    }
    assert_eq!(b.get(&w, LOGIN).await.status, 429);
    w.time.advance(601);
    assert_eq!(b.get(&w, LOGIN).await.status, 303);
}

#[tokio::test]
async fn the_callback_has_a_limit_of_its_own_and_a_refused_call_is_not_counted() {
    let w = world().await;
    let mut b = Browser::new();
    for n in 0..20 {
        let out = b.get(&w, CALLBACK).await;
        assert_eq!(out.login_error().as_deref(), Some("expired"), "{n}");
    }
    assert_eq!(b.get(&w, CALLBACK).await.status, 429);
    // The login route has its own window: the same address can still begin a login.
    assert_eq!(b.get(&w, LOGIN).await.status, 303);
}

#[tokio::test]
async fn a_client_behind_a_proxy_is_one_address_by_the_peer_and_unknown_peers_share_one() {
    let w = start(Setup::open().config(|c| c.attempts_per_address = 1000)).await;
    // Two ports of one address are one client; the IPv6 /64 is one client.
    let mut a = Browser::at("10.0.0.1:1");
    let mut b = Browser::at("10.0.0.1:2");
    for _ in 0..5 {
        a.get(&w, LOGIN).await;
        b.get(&w, LOGIN).await;
    }
    assert_eq!(a.get(&w, LOGIN).await.status, 429);
    let mut v6a = Browser::at("[2001:db8:0:1::1]:1");
    let mut v6b = Browser::at("[2001:db8:0:1:ffff::2]:1");
    for _ in 0..5 {
        v6a.get(&w, LOGIN).await;
        v6b.get(&w, LOGIN).await;
    }
    assert_eq!(v6a.get(&w, LOGIN).await.status, 429);
}

#[tokio::test]
async fn a_body_is_refused_before_anything_is_read_or_written() {
    let w = world().await;
    for (what, headers) in [
        ("a long body", &[("content-length", "2000")][..]),
        ("a chunked body", &[("transfer-encoding", "chunked")]),
        (
            "a length that is not a number",
            &[("content-length", "abc")],
        ),
        (
            "two lengths",
            &[("content-length", "1"), ("content-length", "1")],
        ),
    ] {
        for (method, target) in [("GET", LOGIN), ("GET", CALLBACK), ("POST", LOGIN)] {
            let mut all = headers.to_vec();
            all.push(("origin", "https://meldframe.example"));
            let req = Browser::new().request(method, target, &all);
            let out = w.send(req).await;
            assert_eq!(out.status, 413, "{what} {method} {target}");
            assert!(out.set_cookies().is_empty(), "{what}");
        }
    }
    assert!(w.log.events().is_empty());
}

#[tokio::test]
async fn a_source_of_randomness_that_fails_is_unavailable_and_begins_nothing() {
    let w = start(Setup::open().config(|c| c.entropy = Arc::new(Dry))).await;
    let mut b = Browser::new();
    let out = b.get(&w, LOGIN).await;
    assert_eq!(out.login_error().as_deref(), Some("unavailable"));
    assert!(out.cookie(w.public.login_cookie()).is_none());
    // A callback that gets as far as the new ids cannot make a person without bytes: nothing is written.
    let good = world().await;
    let mut c = Browser::new();
    let url = c.begin(&good, LOGIN).await;
    let back = good.authorize(&url).await;
    assert_eq!(c.get(&good, &back).await.location(), "/");
}

#[tokio::test]
async fn the_routes_are_not_made_for_a_client_whose_redirect_is_not_their_callback() {
    let time = common::Time::at(NOW);
    let idp = common::start(&time).await;
    let make = |origin: &str, tweak: &dyn Fn(&mut SignInConfig)| {
        let public = meldframe_auth::PublicOrigin::parse(origin).unwrap();
        let mut config = SignInConfig::new(public, SignupPolicy::Allowlist);
        tweak(&mut config);
        SignInRoutes::new(
            config,
            client(idp.issuer(), &time),
            Arc::new(Mutex::new(MemoryIdentity::new())),
            Arc::new(meldframe_http_oidc::MemoryLog::new()),
        )
        .err()
    };
    // The test client's redirect address is https://meldframe.example/v1/auth/callback.
    assert_eq!(make("https://meldframe.example", &|_| {}), None);
    assert_eq!(
        make("https://other.example", &|_| {}),
        Some(ConfigError::RedirectMismatch)
    );
    assert_eq!(
        make("http://127.0.0.1:8080", &|_| {}),
        Some(ConfigError::RedirectMismatch)
    );
    for zero in [
        (|c: &mut SignInConfig| c.login_per_minute = 0) as fn(&mut SignInConfig),
        |c| c.callback_per_minute = 0,
        |c| c.attempts_per_address = 0,
        |c| c.session_per_minute = 0,
        |c| c.callback_timeout = std::time::Duration::ZERO,
    ] {
        assert_eq!(
            make("https://meldframe.example", &zero),
            Some(ConfigError::Limit)
        );
    }
}
