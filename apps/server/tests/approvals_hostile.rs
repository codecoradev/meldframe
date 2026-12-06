//! ADR-0022, slice 17: who may use the person's routes for approvals and what a hostile caller gets. A bearer token of any
//! kind is `person_required`; a person of another workspace sees nothing; a page that is not the server's page is
//! refused before its body is read; a method the routes do not take is a 405, and a caller that asks too often is
//! limited. Ids and bodies are in `approvals_input.rs`. Every case ends with the one approval still pending, which a person
//! then answers.

mod approvals_world;
mod mcp_common;
mod principal_world;

use approvals_world::*;
use meldframe_http::{Config, Rate};
use principal_world::{EVERYONE, IMPOSTOR, Who};
use serde_json::json;
use std::time::Duration;

#[tokio::test]
async fn a_bearer_token_of_any_kind_is_person_required_on_both_routes() {
    let (h, id) = waiting().await;
    let everyone = EVERYONE.iter().copied().chain([&IMPOSTOR]);
    for who in everyone.collect::<Vec<&Who>>() {
        let got = seen(request(&h, "GET", "/v1/approvals").bearer_auth(who.token)).await;
        assert_eq!(
            (got.status, got.code()),
            (403, "person_required"),
            "{}: {}",
            who.name,
            got.body
        );
        // The person's own cookie and page beside the token do not make the request a person's: the header decides.
        let req = request(&h, "POST", &decision_path(&id)).bearer_auth(who.token);
        let req = page(req, BEA).header("content-type", "application/json");
        let got = seen(req.body(json!({"decision": "approve"}).to_string())).await;
        assert_eq!(
            (got.status, got.code()),
            (403, "person_required"),
            "{}: {}",
            who.name,
            got.body
        );
    }
    still_waits(&h, &id).await;
}

#[tokio::test]
async fn no_credential_or_one_the_server_does_not_know_is_unauthenticated() {
    let (h, id) = waiting().await;
    let path = decision_path(&id);
    let post =
        |req: reqwest::RequestBuilder| req.header("content-type", "application/json").body("{}");
    let cases = [
        seen(request(&h, "GET", "/v1/approvals")).await,
        seen(request(&h, "GET", "/v1/approvals").bearer_auth("not-a-token-0123456789")).await,
        seen(page(
            request(&h, "GET", "/v1/approvals"),
            "sid-nobody-0123456789abc",
        ))
        .await,
        seen(request(&h, "GET", "/v1/approvals").header("cookie", format!("mf_sid={BEA}"))).await,
        seen(request(&h, "GET", "/v1/approvals").header(
            "cookie",
            format!("__Host-mf_sid={BEA}; __Host-mf_sid={BEA}"),
        ))
        .await,
        seen(post(request(&h, "POST", &path))).await,
        seen(post(
            request(&h, "POST", &path).bearer_auth("nope-0123456789abcdef"),
        ))
        .await,
    ];
    for (n, got) in cases.iter().enumerate() {
        assert_eq!(
            (got.status, got.code()),
            (401, "unauthenticated"),
            "case {n}: {}",
            got.body
        );
        assert!(!got.body.to_string().contains(BEA), "the cookie came back");
    }
    still_waits(&h, &id).await;
}

#[tokio::test]
async fn a_person_of_another_workspace_sees_nothing_and_cannot_answer() {
    let (h, id) = waiting().await;
    let listed = list(&h, CY).await;
    assert_eq!(
        (listed.status, listed.body["total"].as_u64()),
        (200, Some(0)),
        "{}",
        listed.body
    );
    assert!(ids(&listed).is_empty());
    for word in ["approve", "deny"] {
        let got = answer(&h, CY, &id, word).await;
        assert_eq!(
            (got.status, got.code()),
            (404, "approval_not_found"),
            "{}",
            got.body
        );
        assert!(
            !got.body.to_string().contains(&id),
            "the id of another workspace's approval came back"
        );
    }
    // The same answer for an id that never existed: the person cannot tell the two apart.
    let unknown = answer(&h, CY, "apr_00000000000000000000000000000000", "approve").await;
    assert_eq!(
        (unknown.status, unknown.code()),
        (404, "approval_not_found")
    );
    let log = h.spy.server.calls(100);
    assert!(
        log.iter().all(|c| c.tool != "decide_approval"),
        "a refused answer was logged as one"
    );
    still_waits(&h, &id).await;
}

#[tokio::test]
async fn a_person_does_not_answer_the_request_of_an_actor_that_goes_by_their_name() {
    let h = start().await;
    let ops = json!({"ops": [{"key": "k", "command": {"type": "removeNode", "id": "hero"}}]});
    let url = format!("http://{}/v1/files/f/tools/apply_commands", h.addr);
    let asked = reqwest::Client::new()
        .post(url)
        .bearer_auth(IMPOSTOR.token)
        .json(&ops);
    let v: serde_json::Value = asked.send().await.unwrap().json().await.unwrap();
    let id = v["error"]["approvalId"].as_str().expect("asked").to_owned();
    assert_eq!(
        list(&h, BEA).await.body["approvals"][0]["actor"],
        "user:bea"
    );
    let own = answer(&h, BEA, &id, "approve").await;
    assert_eq!(
        (own.status, own.code()),
        (403, "approval_own_request"),
        "{}",
        own.body
    );
    assert_eq!(nodes(&h), 3);
    assert_eq!(
        answer(&h, DEE, &id, "deny").await.status,
        200,
        "another person answers it"
    );
}

#[tokio::test]
async fn a_page_that_is_not_the_servers_is_refused_before_the_body_is_read() {
    let (h, id) = waiting().await;
    let cookie = format!("cookie: __Host-mf_sid={BEA}");
    let origins: [&[&str]; 8] = [
        &["origin: https://evil.example"],
        &["origin: null"],
        &["origin: https://app.example.com/"],
        &["origin: http://app.example.com"],
        &["origin: https://app.example.com:8443"],
        &[
            "origin: https://app.example.com",
            "origin: https://evil.example",
        ],
        &["sec-fetch-site: cross-site"],
        &[],
    ];
    for (n, extra) in origins.iter().enumerate() {
        // The body is an answer that would be taken, with a length that says more than is sent: a refusal that came
        // after a read of the body would hang until the server's body timeout.
        let mut head = format!(
            "POST {} HTTP/1.1\r\nhost: x\r\nconnection: close\r\n{cookie}\r\n",
            decision_path(&id)
        );
        for line in *extra {
            head += &format!("{line}\r\n");
        }
        head += "content-type: application/json\r\ncontent-length: 22\r\n\r\n";
        let got = wire(&h, &head, b"{", Duration::from_secs(3)).await;
        assert_eq!(
            (got.status, got.code().as_str()),
            (403, "origin_not_allowed"),
            "case {n}: {}",
            got.body
        );
    }
    still_waits(&h, &id).await;
}

#[tokio::test]
async fn a_post_with_no_origin_is_taken_when_the_browser_says_it_is_the_same_site() {
    let (h, id) = waiting().await;
    let req = request(&h, "POST", &decision_path(&id)).header("content-type", "application/json");
    let req = req
        .header("cookie", format!("__Host-mf_sid={BEA}"))
        .header("sec-fetch-site", "same-origin");
    let got = seen(req.body(APPROVE.to_vec())).await;
    assert_eq!(got.status, 200, "{}", got.body);
}

#[tokio::test]
async fn the_answers_carry_no_permission_for_another_site_to_read_them() {
    let (h, id) = waiting().await;
    let req =
        page(request(&h, "GET", "/v1/approvals"), BEA).header("origin", "https://evil.example");
    let got = seen(req).await;
    assert_eq!(
        got.status, 200,
        "a read needs no origin; the browser keeps the answer from the other site"
    );
    assert!(got.headers.get("access-control-allow-origin").is_none());
    assert!(
        got.headers
            .get("access-control-allow-credentials")
            .is_none()
    );
    let pre =
        seen(request(&h, "OPTIONS", "/v1/approvals").header("origin", "https://evil.example"))
            .await;
    assert_eq!(pre.status, 405);
    assert!(pre.headers.get("access-control-allow-origin").is_none());
    still_waits(&h, &id).await;
}

#[tokio::test]
async fn a_method_the_route_does_not_take_is_a_405_that_says_which_it_takes() {
    let (h, id) = waiting().await;
    for method in ["PUT", "PATCH", "DELETE", "OPTIONS", "POST"] {
        let got = seen(page(request(&h, method, "/v1/approvals"), BEA)).await;
        assert_eq!(
            (got.status, got.code()),
            (405, "method_not_allowed"),
            "{method}"
        );
        assert_eq!(got.headers["allow"], "GET, HEAD");
    }
    for method in ["GET", "PUT", "PATCH", "DELETE", "OPTIONS"] {
        let got = seen(page(request(&h, method, &decision_path(&id)), BEA)).await;
        assert_eq!(
            (got.status, got.code()),
            (405, "method_not_allowed"),
            "{method}"
        );
        assert_eq!(got.headers["allow"], "POST");
    }
    still_waits(&h, &id).await;
}

#[tokio::test]
async fn a_caller_that_asks_too_often_is_told_to_wait_and_the_approval_is_untouched() {
    let config = Config {
        per_principal: Rate {
            burst: 30,
            per_second: 1,
        },
        ..page_config()
    };
    let h = started(approvals_world::wiring(config)).await;
    let id = ask(&h, "hero", "del-1").await;
    let mut seen_limit = None;
    for _ in 0..60 {
        let got = list(&h, BEA).await;
        if got.status == 429 {
            seen_limit = Some(got);
            break;
        }
    }
    let limited = seen_limit.expect("a caller was never limited");
    assert_eq!(limited.code(), "rate_limited");
    assert!(limited.headers.contains_key("retry-after"));
    // Another person of the same workspace has a budget of their own.
    assert_eq!(ids(&list(&h, DEE).await), std::slice::from_ref(&id));
    let said = answer(&h, DEE, &id, "deny").await;
    assert_eq!(said.status, 200, "{}", said.body);
}
