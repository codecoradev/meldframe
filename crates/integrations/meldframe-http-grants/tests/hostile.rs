//! The hostile cases of the grants routes: another person, another workspace, an agent's credential, a page that is not
//! the server's, ids and bodies that are not what they say, and the budgets.

mod common;

use common::*;
use meldframe_http::Rate;
use serde_json::json;

/// Every route, as a method, a verb and whether it takes a cap.
const ROUTES: [(&str, &str); 5] = [
    ("POST", "approve"),
    ("POST", "deny"),
    ("DELETE", ""),
    ("POST", "allow-again"),
    ("POST", "retry-revoke"),
];

fn call<'a>(method: &'a str, id: &str, verb: &str) -> Ask<'a> {
    let url = path(id, verb);
    match method {
        "POST" => Ask::post(&url),
        "DELETE" => Ask::delete(&url),
        _ => Ask::get(&url),
    }
}

#[tokio::test]
async fn another_person_in_another_workspace_sees_and_changes_nothing() {
    let w = world().await;
    let id = w.pending().await.id;

    let list = w.send(Ask::get("/v1/grants").page(BOB_COOKIE)).await;
    assert_eq!(list.status(), 200);
    assert_eq!(list.json()["total"], 0);
    assert_eq!(list.json()["grants"].as_array().unwrap().len(), 0);

    for (method, verb) in ROUTES {
        let a = w
            .send(call(method, id.as_str(), verb).page(BOB_COOKIE))
            .await;
        assert_eq!(a.status(), 404, "{method} {verb}: {a:?}");
        assert_eq!(a.code(), "grant_not_found", "the same as no grant at all");
    }
    assert_eq!(w.state(id.as_str()).as_str(), "pending");
    assert!(w.audited().is_empty());
    assert!(w.ended.lock().unwrap().is_empty());
    // And a grant that does not exist answers the same words.
    let none = GrantId::from_entropy(&[5; meldframe_identity::ID_ENTROPY]);
    let a = w
        .send(call("POST", none.as_str(), "approve").page(BOB_COOKIE))
        .await;
    assert_eq!((a.status(), a.code().as_str()), (404, "grant_not_found"));
}

use meldframe_identity::GrantId;

#[tokio::test]
async fn bobs_own_grant_is_his_and_adas_stays_pending() {
    let w = world().await;
    let ada = w.pending().await;
    let bob = w.pending_for(AGENT, BOB, &w.bob).await;
    assert_ne!(ada.id, bob.id);
    let list = w.send(Ask::get("/v1/grants").page(BOB_COOKIE)).await.json();
    assert_eq!(list["total"], 1);
    assert_eq!(list["grants"][0]["id"], bob.id.as_str());
    let ok = w
        .send(call("POST", bob.id.as_str(), "approve").page(BOB_COOKIE))
        .await;
    assert_eq!(ok.status(), 200);
    assert_eq!(w.state(ada.id.as_str()).as_str(), "pending");
}

#[tokio::test]
async fn an_agents_bearer_is_never_a_person() {
    let w = world().await;
    let id = w.pending().await.id;
    let ok = w
        .send(call("POST", id.as_str(), "approve").page(ADA_COOKIE))
        .await;
    assert_eq!(ok.status(), 200);
    // The agent is let in everywhere else, and here it is refused by its kind, whatever the cap.
    let token = w.token();
    let list = w.send(Ask::get("/v1/grants").bearer(&token)).await;
    assert_eq!(
        (list.status(), list.code().as_str()),
        (403, "person_required")
    );
    for (method, verb) in ROUTES {
        let a = w.send(call(method, id.as_str(), verb).bearer(&token)).await;
        assert_eq!(
            (a.status(), a.code().as_str()),
            (403, "person_required"),
            "{method} {verb}"
        );
    }
    assert_eq!(w.audited(), [("grant_approved", "approved")]);
    assert!(
        w.call(&token).await.is_ok(),
        "nothing changed for the agent"
    );
}

#[tokio::test]
async fn an_agent_that_borrows_a_persons_actor_is_still_an_agent() {
    let w = world().await;
    let id = w.pending().await.id;
    for (method, verb) in ROUTES {
        let a = w
            .send(call(method, id.as_str(), verb).bearer(IMPOSTOR))
            .await;
        assert_eq!(
            (a.status(), a.code().as_str()),
            (403, "person_required"),
            "{method} {verb}: the kind is the credential's, the actor string proves nothing"
        );
    }
    let list = w.send(Ask::get("/v1/grants").bearer(IMPOSTOR)).await;
    assert_eq!(list.code(), "person_required");
    assert_eq!(w.state(id.as_str()).as_str(), "pending");
}

#[tokio::test]
async fn a_pending_agent_cannot_approve_itself() {
    let w = world().await;
    let id = w.pending().await.id;
    let token = w.token();
    let a = w
        .send(call("POST", id.as_str(), "approve").bearer(&token))
        .await;
    assert_eq!(a.status(), 403, "{a:?}");
    assert_eq!(a.code(), "grant_pending", "the credential is refused first");
    assert_eq!(w.state(id.as_str()).as_str(), "pending");
}

#[tokio::test]
async fn no_credential_is_401_and_a_bad_cookie_is_401() {
    let w = world().await;
    let id = w.pending().await.id;
    for ask in [
        Ask::get("/v1/grants"),
        call("POST", id.as_str(), "approve").header("origin", APP),
        call("POST", id.as_str(), "approve").page("__Host-mf_sid=not-a-session-0123456789"),
        call("POST", id.as_str(), "approve").page("mf_sid=ada-session-cookie-0123456789"),
        call("POST", id.as_str(), "approve").page("nonsense"),
    ] {
        let a = w.send(ask).await;
        assert_eq!(a.status(), 401, "{a:?}");
        assert_eq!(a.code(), "unauthenticated");
    }
    assert_eq!(w.state(id.as_str()).as_str(), "pending");
}

#[tokio::test]
async fn a_change_from_another_page_is_refused_before_anything_is_read() {
    let w = world().await;
    let id = w.pending().await.id;
    let wrong_origins = [
        Some("https://evil.example"),
        Some("http://meldframe.example"),
        Some("https://meldframe.example:8443"),
        Some("null"),
        None,
    ];
    for origin in wrong_origins {
        for (method, verb) in ROUTES {
            let mut ask = call(method, id.as_str(), verb).header("cookie", ADA_COOKIE);
            if let Some(o) = origin {
                ask = ask.header("origin", o);
            }
            let a = w.send(ask).await;
            assert_eq!(a.status(), 403, "{origin:?} {method} {verb}: {a:?}");
            assert_eq!(a.code(), "origin_not_allowed");
        }
    }
    // The body is not read before the origin is: one over the cap is the origin's refusal, not the body's.
    let big = "x".repeat(10_000);
    let a = w
        .send(
            call("POST", id.as_str(), "approve")
                .header("cookie", ADA_COOKIE)
                .header("origin", "https://evil.example")
                .body(&big),
        )
        .await;
    assert_eq!(a.code(), "origin_not_allowed");
    assert_eq!(w.state(id.as_str()).as_str(), "pending");
    assert!(w.audited().is_empty());
}

#[tokio::test]
async fn a_same_origin_fetch_without_an_origin_header_is_the_page_and_a_cross_site_one_is_not() {
    let w = world().await;
    let id = w.pending().await.id;
    let cross = w
        .send(
            call("POST", id.as_str(), "approve")
                .header("cookie", ADA_COOKIE)
                .header("sec-fetch-site", "cross-site"),
        )
        .await;
    assert_eq!(cross.code(), "origin_not_allowed");
    let same = w
        .send(
            call("POST", id.as_str(), "approve")
                .header("cookie", ADA_COOKIE)
                .header("sec-fetch-site", "same-origin"),
        )
        .await;
    assert_eq!(same.status(), 200, "{same:?}");
}

#[tokio::test]
async fn a_list_needs_no_origin_and_changes_nothing() {
    let w = world().await;
    w.pending().await;
    let a = w
        .send(Ask::get("/v1/grants").header("cookie", ADA_COOKIE))
        .await;
    assert_eq!(a.status(), 200, "{a:?}");
}

#[tokio::test]
async fn an_id_that_is_not_a_grant_id_is_refused_before_the_table_is_asked() {
    let w = world().await;
    w.pending().await;
    let long = "g".repeat(300);
    let bad = [
        "x",
        "grant_",
        "gnt_",
        "../etc/passwd",
        "%2e%2e",
        "GRANT_AAAA",
        long.as_str(),
        "%00",
        "a%20b",
        "\u{202e}abc",
    ];
    for id in bad {
        for (method, verb) in ROUTES {
            let a = w.send(call(method, id, verb).page(ADA_COOKIE)).await;
            assert!(
                matches!(a.status(), 400 | 404),
                "{id:?} {method} {verb}: {a:?}"
            );
            // A path the router cannot match has no body; every other refusal has the API's shape.
            if !a.text.is_empty() {
                assert!(a.json()["error"]["code"].is_string(), "{a:?}");
            }
            assert!(!a.text.contains("passwd"), "the id is never echoed");
        }
    }
    assert!(w.audited().is_empty());
}

#[tokio::test]
async fn a_cap_is_what_the_body_says_exactly() {
    let w = world().await;
    let id = w.pending().await.id;
    let url = path(id.as_str(), "approve");
    let wrong = [
        r#"{"cap":[]}"#,
        r#"{"cap":["read","read"]}"#,
        r#"{"cap":["admin"]}"#,
        r#"{"cap":["Read"]}"#,
        r#"{"cap":"read"}"#,
        r#"{"cap":["read"],"person":"per_other"}"#,
        r#"{"workspace":"ws_other"}"#,
        r#"["read"]"#,
        "null",
        "{",
        "read",
    ];
    for body in wrong {
        let a = w.send(Ask::post(&url).page(ADA_COOKIE).body(body)).await;
        assert_eq!(a.status(), 400, "{body}: {a:?}");
        assert_eq!(a.code(), "bad_request");
    }
    assert_eq!(w.state(id.as_str()).as_str(), "pending");
    // A route with no cap takes none.
    for body in [r#"{"cap":["read"]}"#, "[]", "x"] {
        let a = w
            .send(
                Ask::post(&path(id.as_str(), "deny"))
                    .page(ADA_COOKIE)
                    .body(body),
            )
            .await;
        assert_eq!(a.status(), 400, "{body}: {a:?}");
    }
    assert_eq!(w.state(id.as_str()).as_str(), "pending");
}

#[tokio::test]
async fn a_body_over_the_bound_is_refused_by_its_length_and_by_its_bytes() {
    let w = world().await;
    let id = w.pending().await.id;
    let url = path(id.as_str(), "approve");
    let big = json!({"cap": ["read"], "note": "x".repeat(400)}).to_string();
    let a = w.send(Ask::post(&url).page(ADA_COOKIE).body(&big)).await;
    assert_eq!(a.status(), 413, "{a:?}");
    assert_eq!(a.code(), "too_large");
    let huge = " ".repeat(100_000);
    let a = w.send(Ask::post(&url).page(ADA_COOKIE).body(&huge)).await;
    assert_eq!(a.status(), 413, "{a:?}");
    assert_eq!(w.state(id.as_str()).as_str(), "pending");
}

#[tokio::test]
async fn the_per_address_budget_holds_before_anything_else() {
    let w = world_with(|c| {
        c.per_client = Rate {
            burst: 3,
            per_second: 1,
        };
    })
    .await;
    let mut codes = Vec::new();
    for _ in 0..6 {
        let a = w
            .from([10, 9, 9, 9], Ask::get("/v1/grants").page(ADA_COOKIE))
            .await;
        codes.push(a.status());
    }
    assert_eq!(&codes[..3], [200, 200, 200], "{codes:?}");
    assert!(codes[3..].iter().all(|c| *c == 429), "{codes:?}");
    // Another address has a budget of its own.
    let other = w
        .from([10, 8, 8, 8], Ask::get("/v1/grants").page(ADA_COOKIE))
        .await;
    assert_eq!(other.status(), 200);
}

#[tokio::test]
async fn the_per_person_budget_holds_across_addresses_and_spares_the_other_person() {
    let w = world_with(|c| {
        c.per_principal = Rate {
            burst: 2,
            per_second: 1,
        };
    })
    .await;
    let mut codes = Vec::new();
    for n in 0..5u8 {
        let a = w
            .from([10, 0, 1, n], Ask::get("/v1/grants").page(ADA_COOKIE))
            .await;
        codes.push(a.status());
    }
    assert_eq!(&codes[..2], [200, 200], "{codes:?}");
    assert!(codes[2..].iter().all(|c| *c == 429), "{codes:?}");
    let bob = w
        .from([10, 0, 2, 1], Ask::get("/v1/grants").page(BOB_COOKIE))
        .await;
    assert_eq!(bob.status(), 200);
}

#[tokio::test]
async fn the_methods_the_routes_do_not_have_are_405() {
    let w = world().await;
    let id = w.pending().await.id;
    for (method, url) in [
        ("PUT", path(id.as_str(), "")),
        ("PATCH", path(id.as_str(), "")),
        ("GET", path(id.as_str(), "approve")),
        ("DELETE", path(id.as_str(), "approve")),
        ("POST", "/v1/grants".to_owned()),
        ("DELETE", "/v1/grants".to_owned()),
    ] {
        let mut ask = Ask::get(&url).page(ADA_COOKIE);
        ask.method = method;
        let a = w.send(ask).await;
        assert_eq!(a.status(), 405, "{method} {url}: {a:?}");
    }
    assert_eq!(w.state(id.as_str()).as_str(), "pending");
}

#[tokio::test]
async fn a_disabled_person_decides_nothing() {
    use meldframe_identity::IdentityStore;
    let w = world().await;
    let id = w.pending().await.id;
    w.store
        .lock()
        .unwrap()
        .disable(&w.ada.person.id, w.time.ms())
        .expect("disabled");
    // The session ended with the person, so the cookie is no credential at all.
    let a = w
        .send(call("POST", id.as_str(), "approve").page(ADA_COOKIE))
        .await;
    assert_eq!(a.status(), 401, "{a:?}");
    assert_eq!(
        w.state(id.as_str()).as_str(),
        "revoked",
        "disabling ended the grant"
    );
}
