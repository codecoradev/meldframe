//! `POST /v1/session/logout` (ADR-0022, slice 12): a person signs out of this session or of every session. The fake
//! provider signs the person in, the routes are called in process as a page would call them, and the authenticator that
//! the routes build says whether a cookie still makes a person.

mod common;

use common::signin::*;
use common::signout::*;
use meldframe_http_oidc::SignOutConfig;
use meldframe_identity_pg::EventKind;

const CLEARED: &str = "__Host-mf_sid=; Secure; HttpOnly; SameSite=Lax; Path=/; Max-Age=0";

async fn signed_in<S, L>(r: &Rig<S, L>) -> Browser
where
    S: meldframe_identity::IdentityStore + Send + 'static,
    L: meldframe_http_oidc::AuthLog,
{
    let mut b = Browser::new();
    let out = b.sign_in(&r.w).await;
    assert_eq!(out.status, 303, "{}", out.body);
    assert!(b.session(&r.w).is_some(), "a session cookie");
    b
}

#[tokio::test]
async fn signing_out_ends_this_session_and_no_other_and_clears_the_cookie() {
    let r = rig().await;
    let mut a = signed_in(&r).await;
    let b = signed_in(&r).await;
    let (cookie_a, cookie_b) = (a.session(&r.w).unwrap(), b.session(&r.w).unwrap());
    assert!(r.live(&cookie_a).await && r.live(&cookie_b).await);

    let out = r.logout(&mut a, "").await;

    assert_eq!(out.status, 204, "{}", out.body);
    assert_eq!(out.body, "");
    assert_eq!(out.cookie("__Host-mf_sid").as_deref(), Some(CLEARED));
    assert!(a.session(&r.w).is_none(), "the browser dropped the cookie");
    assert!(!r.live(&cookie_a).await, "this session is over");
    assert!(r.live(&cookie_b).await, "the other session is not");
    let rows = r.rows(EventKind::SignOut);
    assert_eq!(rows.len(), 1);
    assert_eq!(rows[0].code, "signed_out");
    assert!(rows[0].person.is_some() && rows[0].workspace.is_some());
}

#[tokio::test]
async fn all_true_ends_every_session_of_the_person() {
    let r = rig().await;
    let mut a = signed_in(&r).await;
    let b = signed_in(&r).await;
    let (cookie_a, cookie_b) = (a.session(&r.w).unwrap(), b.session(&r.w).unwrap());
    // A lookup puts both in the authenticator's index, which only a revocation clears.
    assert!(r.live(&cookie_a).await && r.live(&cookie_b).await);

    let out = r.logout(&mut a, r#"{"all": true}"#).await;

    assert_eq!(out.status, 204, "{}", out.body);
    assert_eq!(out.cookie("__Host-mf_sid").as_deref(), Some(CLEARED));
    assert!(!r.live(&cookie_a).await);
    assert!(
        !r.live(&cookie_b).await,
        "the other browser is signed out too"
    );
    assert_eq!(r.codes(EventKind::SignOut), ["signed_out_everywhere"]);
}

#[tokio::test]
async fn all_false_is_this_session_alone_and_an_empty_object_is_refused() {
    let r = rig().await;
    let mut a = signed_in(&r).await;
    let b = signed_in(&r).await;
    let cookie_b = b.session(&r.w).unwrap();

    let refused = r.logout(&mut a, "{}").await;
    assert_eq!(refused.status, 400, "{}", refused.body);
    assert!(a.session(&r.w).is_some(), "a refused call ends nothing");

    let out = r.logout(&mut a, r#"{"all":false}"#).await;
    assert_eq!(out.status, 204);
    assert!(a.session(&r.w).is_none());
    assert!(r.live(&cookie_b).await);
}

#[tokio::test]
async fn signing_out_twice_is_the_same_answer_and_writes_one_row() {
    let r = rig().await;
    let mut a = signed_in(&r).await;
    let cookie = a.session(&r.w).unwrap();
    assert_eq!(r.logout(&mut a, "").await.status, 204);

    // The page sends the old cookie again, as a second tab would.
    let mut stale = Browser::new();
    stale.jar.insert("__Host-mf_sid".to_owned(), cookie);
    let again = r.logout(&mut stale, "").await;
    assert_eq!(again.status, 204);
    assert_eq!(again.cookie("__Host-mf_sid").as_deref(), Some(CLEARED));
    // No cookie at all is the same.
    let mut none = Browser::new();
    assert_eq!(r.logout(&mut none, "").await.status, 204);
    assert_eq!(r.rows(EventKind::SignOut).len(), 1);
}

#[tokio::test]
async fn all_needs_a_live_session_and_clears_the_cookie_it_was_given() {
    let r = rig().await;
    let mut none = Browser::new();
    let out = r.logout(&mut none, r#"{"all": true}"#).await;
    assert_eq!(out.status, 401, "{}", out.body);
    assert!(out.body.contains("\"unauthenticated\""));

    let mut a = signed_in(&r).await;
    let cookie = a.session(&r.w).unwrap();
    assert_eq!(r.logout(&mut a, "").await.status, 204);
    let mut stale = Browser::new();
    stale.jar.insert("__Host-mf_sid".to_owned(), cookie);
    let out = r.logout(&mut stale, r#"{"all": true}"#).await;
    assert_eq!(out.status, 401);
    assert_eq!(out.cookie("__Host-mf_sid").as_deref(), Some(CLEARED));
    assert!(
        r.rows(EventKind::SignOut).len() == 1,
        "only the first sign-out wrote"
    );
}

#[tokio::test]
async fn a_request_that_is_not_from_our_page_ends_nothing() {
    let r = rig().await;
    let a = signed_in(&r).await;
    let cookie = a.session(&r.w).unwrap();
    let cases: [&[(&str, &str)]; 6] = [
        &[],
        &[("origin", "https://evil.example")],
        &[("origin", "null")],
        &[("origin", "https://meldframe.example.evil.example")],
        &[("sec-fetch-site", "cross-site")],
        &[("sec-fetch-site", "same-site")],
    ];
    for headers in cases {
        let req = with_body(a.request("POST", "/v1/session/logout", headers), b"");
        let out = r.send(req).await;
        assert_eq!(out.status, 403, "{headers:?}: {}", out.body);
        assert!(out.body.contains("origin_not_allowed"));
        assert!(r.live(&cookie).await, "{headers:?} must end nothing");
    }
    // `sec-fetch-site: same-origin` and `none` (a typed address) with no Origin are the page's own.
    let ok = with_body(
        a.request(
            "POST",
            "/v1/session/logout",
            &[("sec-fetch-site", "same-origin")],
        ),
        b"",
    );
    assert_eq!(r.send(ok).await.status, 204);
    assert!(!r.live(&cookie).await);
}

#[tokio::test]
async fn the_body_is_bounded_typed_and_strict() {
    let r = rig().await;
    let a = signed_in(&r).await;
    let cookie = a.session(&r.w).unwrap();
    let json = |body: &str, media: &str| {
        let origin = r.w.public.as_str();
        with_body(
            a.request(
                "POST",
                "/v1/session/logout",
                &[("origin", origin), ("content-type", media)],
            ),
            body.as_bytes(),
        )
    };
    let refused: [(&str, &str, u16); 12] = [
        (r#"{"all": true}"#, "text/plain", 415),
        (r#"{"all": true}"#, "application/x-www-form-urlencoded", 415),
        (r#"{"all": true}"#, "application/json; charset=latin1", 415),
        (r#"{"all": true, "all": false}"#, "application/json", 400),
        (r#"{"all": true, "extra": 1}"#, "application/json", 400),
        (r#"{"all": "true"}"#, "application/json", 400),
        (r#"{"all": 1}"#, "application/json", 400),
        (r#"{"all": null}"#, "application/json", 400),
        (r#"[true]"#, "application/json", 400),
        ("true", "application/json", 400),
        (r#"{"all": true"#, "application/json", 400),
        (r#"{"all": true}   {"all": true}"#, "application/json", 400),
    ];
    for (body, media, status) in refused {
        let out = r.send(json(body, media)).await;
        assert_eq!(out.status, status, "{body} as {media}: {}", out.body);
        assert!(r.live(&cookie).await, "{body}: a refused body ends nothing");
    }
    let long = format!(r#"{{"all": true, "pad": "{}"}}"#, "x".repeat(100));
    let out = r.send(json(&long, "application/json")).await;
    assert_eq!(out.status, 413, "{}", out.body);
    assert!(r.live(&cookie).await);

    // A chunked body declares no length, so it is refused before it is read.
    let chunked = a.request(
        "POST",
        "/v1/session/logout",
        &[
            ("origin", r.w.public.as_str()),
            ("content-type", "application/json"),
            ("transfer-encoding", "chunked"),
        ],
    );
    assert_eq!(r.send(chunked).await.status, 413);
    assert!(r.live(&cookie).await);
}

#[tokio::test]
async fn only_post_is_taken_and_every_answer_is_not_cached() {
    let r = rig().await;
    let a = signed_in(&r).await;
    let cookie = a.session(&r.w).unwrap();
    for method in ["GET", "HEAD", "PUT", "DELETE", "PATCH", "OPTIONS"] {
        let out = r.send(a.request(method, "/v1/session/logout", &[])).await;
        assert_eq!(out.status, 405, "{method}");
        assert_eq!(out.header("allow"), Some("POST"));
        assert_eq!(out.header("cache-control"), Some("no-store"), "{method}");
    }
    assert!(r.live(&cookie).await, "a GET must not sign anyone out");
    let ok = r.send(r.logout_request(&a, "")).await;
    assert_eq!(ok.status, 204);
    assert_eq!(ok.header("cache-control"), Some("no-store"));
}

#[tokio::test]
async fn the_calls_of_one_address_are_limited_to_thirty_a_minute() {
    let r = rig().await;
    let mut none = Browser::new();
    for n in 1..=30 {
        let out = r.logout(&mut none, "").await;
        assert_eq!(out.status, 204, "call {n}");
    }
    let out = r.logout(&mut none, "").await;
    assert_eq!(out.status, 429, "{}", out.body);
    assert!(out.header("retry-after").is_some());
    // Another address has its own count.
    let mut other = Browser::at("10.0.0.8:4000");
    assert_eq!(r.logout(&mut other, "").await.status, 204);
}

#[tokio::test]
async fn a_store_that_cannot_answer_is_a_503_that_keeps_the_cookie_and_can_be_sent_again() {
    let r = rig().await;
    let mut a = signed_in(&r).await;
    let cookie = a.session(&r.w).unwrap();
    poison(&r.w.store);

    let out = r.logout(&mut a, "").await;
    assert_eq!(out.status, 503, "{}", out.body);
    assert!(out.body.contains("\"retryable\":true"));
    assert!(
        a.session(&r.w).is_some(),
        "the cookie stays, so the page can try again"
    );
    let all = r.logout(&mut a, r#"{"all": true}"#).await;
    assert_eq!(all.status, 503, "{}", all.body);

    heal(&r.w.store);
    assert!(
        r.live(&cookie).await,
        "nothing was ended while the store was down"
    );
    assert_eq!(r.logout(&mut a, "").await.status, 204);
    assert!(!r.live(&cookie).await);
}

#[tokio::test]
async fn nothing_in_an_answer_names_the_session_the_person_or_the_provider() {
    let r = rig().await;
    let mut a = signed_in(&r).await;
    let cookie = a.session(&r.w).unwrap();
    let out = r.logout(&mut a, r#"{"all": true}"#).await;
    let everything = format!("{} {:?}", out.body, out.headers);
    for secret in [cookie.as_str(), "gh_person_1", "mf_web_client"] {
        assert!(!everything.contains(secret), "{secret} leaked");
    }
    // The 401 does not say who the cookie was either.
    let mut stale = Browser::new();
    stale.jar.insert("__Host-mf_sid".to_owned(), cookie.clone());
    let out = r.logout(&mut stale, r#"{"all": true}"#).await;
    assert!(!format!("{} {:?}", out.body, out.headers).contains(&cookie[..]));
}

#[tokio::test]
async fn a_post_to_login_ends_the_old_session_and_says_so_in_the_log() {
    let r = rig().await;
    let mut a = signed_in(&r).await;
    let cookie = a.session(&r.w).unwrap();

    let out = a.post(&r.w, LOGIN).await;

    assert_eq!(out.status, 303, "{}", out.body);
    assert!(
        !r.live(&cookie).await,
        "the login that came after a POST starts from nothing"
    );
    assert_eq!(r.codes(EventKind::SignOut), ["signed_out_for_login"]);
}

#[tokio::test]
async fn a_sign_in_that_replaces_a_session_says_so_in_the_log() {
    let r = rig().await;
    let mut a = signed_in(&r).await;
    let old = a.session(&r.w).unwrap();

    let out = a.sign_in(&r.w).await;

    assert_eq!(out.status, 303, "{}", out.body);
    let new = a.session(&r.w).unwrap();
    assert_ne!(old, new);
    assert!(!r.live(&old).await, "the session the browser had ends");
    assert!(r.live(&new).await);
    assert_eq!(r.codes(EventKind::SignOut), ["replaced_by_sign_in"]);
}

#[tokio::test]
async fn the_routes_are_not_made_with_a_rate_or_a_capacity_of_zero() {
    let r = rig().await;
    let zero = |f: fn(&mut SignOutConfig)| {
        let mut config = SignOutConfig::default();
        f(&mut config);
        meldframe_http_oidc::SignOutRoutes::new(&r.w.routes, config).is_err()
    };
    assert!(zero(|c| c.logout_per_minute = 0));
    assert!(zero(|c| c.backchannel_per_minute = 0));
    assert!(zero(|c| c.refused_rows_per_hour = 0));
    assert!(zero(|c| c.replay_capacity = 0));
    assert!(zero(|c| c.replay_capacity = usize::MAX));
}
