//! ADR-0022, slice 17: what the decision route does with a path or a body that is not its own. An id that is not the shape
//! of an approval, a body that is not exactly one decision, one over the bound, one that is not declared as JSON, one that
//! stops coming, and a list asked with a body are refused with the transport's codes and change nothing: every case ends
//! with the one approval still pending, which a person then answers.

mod approvals_world;
mod mcp_common;
mod principal_world;

use approvals_world::*;
use meldframe_http::Config;
use std::time::Duration;

#[tokio::test]
async fn an_id_that_is_not_the_shape_of_an_approval_is_refused_and_never_repeated() {
    let (h, id) = waiting().await;
    let long = format!("apr_{}", "ab".repeat(300));
    let bad_ids = [
        "apr_deadbeefdeadbeefdeadbeefdeadbeef0".to_owned(),
        "apr_deadbeefdeadbeefdeadbeefdeadbee".to_owned(),
        "apr_DEADBEEFDEADBEEFDEADBEEFDEADBEEF".to_owned(),
        "apr_deadbeefdeadbeefdeadbeefdeadbeeg".to_owned(),
        "apr_deadbeefdeadbeefdeadbeefdead%E2%80%AEef".to_owned(),
        "apr_deadbeefdeadbeefdeadbeefdeadbe%00f".to_owned(),
        "apr_deadbeefdeadbeefdeadbeefdeadbe%20f".to_owned(),
        "apr_deadbeefdeadbeefdeadbeefdeadbe%FFf".to_owned(),
        "%2e%2e%2fdeadbeef".to_owned(),
        "..%2f..%2fv1%2fdeadbeef".to_owned(),
        "apr_deadbeefdeadbeefdeadbeefdeadbeef%2fdecision".to_owned(),
        "apr_deadbeefdeadbeefdeadbeefdeadbeef;x".to_owned(),
        long,
    ];
    for bad in bad_ids {
        let got = post(
            &h,
            &format!("/v1/approvals/{bad}/decision"),
            &[JSON],
            APPROVE,
        )
        .await;
        assert_eq!(
            (got.status, got.code().as_str()),
            (400, "bad_request"),
            "{bad}: {}",
            got.body
        );
        assert!(
            !got.body.contains("deadbeef"),
            "{bad}: the id came back: {}",
            got.body
        );
    }
    // A well formed id nobody has: the same refusal as another workspace's, and no echo.
    let none = post(
        &h,
        "/v1/approvals/apr_deadbeefdeadbeefdeadbeefdeadbeef/decision",
        &[JSON],
        APPROVE,
    )
    .await;
    assert_eq!(
        (none.status, none.code().as_str()),
        (404, "approval_not_found"),
        "{}",
        none.body
    );
    assert!(!none.body.contains("deadbeef"));
    still_waits(&h, &id).await;
}

#[tokio::test]
async fn a_body_that_is_not_exactly_one_decision_is_refused_and_changes_nothing() {
    let (h, id) = waiting().await;
    let path = decision_path(&id);
    let bodies: [&[u8]; 17] = [
        b"",
        b"{}",
        b"null",
        b"[]",
        br#""approve""#,
        br#"{"decision":"Approve"}"#,
        br#"{"decision":"approve "}"#,
        br#"{"decision":true}"#,
        br#"{"decision":"approve","note":"x"}"#,
        br#"{"decision":"deny","decision":"approve"}"#,
        br#"{"decision":"approve","decision":"deny"}"#,
        b"{\"decision\":\"appr\\u006fve\"}",
        br#"{"decision":"approve"}{"decision":"approve"}"#,
        br#"{"decision":"approve"}x"#,
        b"\xEF\xBB\xBF{\"decision\":\"approve\"}",
        b"{\"decision\":\"\xFF\"}",
        br#"{"decision":"approve""#,
    ];
    for body in bodies {
        let got = post(&h, &path, &[JSON], body).await;
        assert_eq!(
            (got.status, got.code().as_str()),
            (400, "bad_request"),
            "{body:?}: {}",
            got.body
        );
    }
    still_waits(&h, &id).await;
}

#[tokio::test]
async fn a_body_over_the_bound_is_refused_by_its_length_and_by_its_bytes() {
    let (h, id) = waiting().await;
    let path = decision_path(&id);
    let padded = |n: usize| [APPROVE, " ".repeat(n - APPROVE.len()).as_bytes()].concat();
    let declared = post(&h, &path, &[JSON], &padded(65)).await;
    assert_eq!(
        (declared.status, declared.code().as_str()),
        (413, "too_large"),
        "{}",
        declared.body
    );
    // The length is judged before a byte is waited for: a body that says it is huge and sends three is refused at once.
    let mut head = format!("POST {path} HTTP/1.1\r\nhost: x\r\nconnection: close\r\n");
    for line in page_lines() {
        head += &format!("{line}\r\n");
    }
    head += &format!("{JSON}\r\ncontent-length: 100000\r\n\r\n");
    let promised = wire(&h, &head, b"{ }", Duration::from_secs(3)).await;
    assert_eq!(
        (promised.status, promised.code().as_str()),
        (413, "too_large"),
        "{}",
        promised.body
    );
    // No length to judge by: a body that is sent in chunks is cut at the bound as it is read.
    let big = format!("{:x}\r\n{}\r\n0\r\n\r\n", 1000, " ".repeat(1000));
    let head = format!(
        "POST {path} HTTP/1.1\r\nhost: x\r\nconnection: close\r\n{}\r\n{}\r\n{JSON}\r\ntransfer-encoding: chunked\r\n\r\n",
        page_lines()[0],
        page_lines()[1]
    );
    let chunked = wire(&h, &head, big.as_bytes(), Duration::from_secs(5)).await;
    assert_eq!(
        (chunked.status, chunked.code().as_str()),
        (413, "too_large"),
        "{}",
        chunked.body
    );
    // The bound is exact: 64 bytes that say one decision are taken.
    let exact = post(&h, &path, &[JSON], &padded(64)).await;
    assert_eq!(exact.status, 200, "{}", exact.body);
}

#[tokio::test]
async fn a_body_that_is_not_declared_as_json_is_a_415() {
    let (h, id) = waiting().await;
    let path = decision_path(&id);
    let types: [&[&str]; 7] = [
        &[],
        &["content-type: text/plain"],
        &["content-type: application/jsonx"],
        &["content-type: application/x-www-form-urlencoded"],
        &["content-type: multipart/form-data; boundary=x"],
        &[JSON, "content-type: text/plain"],
        &[JSON, JSON],
    ];
    for (n, lines) in types.iter().enumerate() {
        let got = post(&h, &path, lines, APPROVE).await;
        assert_eq!(
            (got.status, got.code().as_str()),
            (415, "unsupported_media_type"),
            "case {n}: {}",
            got.body
        );
    }
    let charset = post(
        &h,
        &path,
        &["content-type: Application/JSON; charset=utf-8"],
        APPROVE,
    )
    .await;
    assert_eq!(charset.status, 200, "{}", charset.body);
}

#[tokio::test]
async fn a_body_that_stops_coming_is_a_408_and_changes_nothing() {
    let config = Config {
        body_timeout: Duration::from_millis(300),
        ..page_config()
    };
    let h = started(approvals_world::wiring(config)).await;
    let id = ask(&h, "hero", "del-1").await;
    let mut head = format!(
        "POST {} HTTP/1.1\r\nhost: x\r\nconnection: close\r\n",
        decision_path(&id)
    );
    for line in page_lines() {
        head += &format!("{line}\r\n");
    }
    head += &format!("{JSON}\r\ncontent-length: 22\r\n\r\n");
    let got = wire(&h, &head, b"{\"deci", Duration::from_secs(5)).await;
    assert_eq!(
        (got.status, got.code().as_str()),
        (408, "request_timeout"),
        "{}",
        got.body
    );
    still_waits(&h, &id).await;
}

#[tokio::test]
async fn a_list_asked_with_a_body_is_refused() {
    let (h, id) = waiting().await;
    let with = seen(page(request(&h, "GET", "/v1/approvals"), BEA).body("{}")).await;
    assert_eq!(
        (with.status, with.code()),
        (400, "bad_request"),
        "{}",
        with.body
    );
    let head = format!(
        "GET /v1/approvals HTTP/1.1\r\nhost: x\r\nconnection: close\r\n{}\r\n{}\r\ntransfer-encoding: chunked\r\n\r\n",
        page_lines()[0],
        page_lines()[1]
    );
    let chunked = wire(&h, &head, b"2\r\n{}\r\n0\r\n\r\n", Duration::from_secs(5)).await;
    assert_eq!(
        (chunked.status, chunked.code().as_str()),
        (400, "bad_request"),
        "{}",
        chunked.body
    );
    still_waits(&h, &id).await;
}
