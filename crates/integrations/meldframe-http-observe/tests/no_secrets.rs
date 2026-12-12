//! The log never holds what a request carried: a secret in the path, the query, a header, a cookie, the body, the
//! method or a request id the caller sent is not in a line, in either format, and the line holds what it should.

mod common;

use axum::body::Body;
use axum::http::Request;
use common::{SECRETS, router, send};
use meldframe_http_observe::{Format, Metrics};
use std::sync::Arc;
use tracing::level_filters::LevelFilter;

fn hostile() -> Request<Body> {
    Request::builder()
        .method("POST")
        .uri("/v1/files/SECRET-FILE-name-91?token=SECRET-QUERY-92&email=secret.person@example.com")
        .header("authorization", "Bearer SECRET-BEARER-93")
        .header("cookie", "mf_sid=SECRET-COOKIE-94")
        .header("x-request-id", "SECRET-ID-96")
        .header("x-meldframe-client-version", "SECRET-SUBJECT-97")
        .header("content-type", "application/json")
        .body(Body::from(
            r#"{"ops":[{"command":{"op":"addNode","name":"SECRET-BODY-95","text":"secret.person@example.com"}}]}"#,
        ))
        .unwrap()
}

#[tokio::test]
async fn a_request_with_a_secret_everywhere_leaves_none_of_it_in_the_log() {
    for format in [Format::Text, Format::Json] {
        let app = router(Arc::new(Metrics::new()));
        let (response, log) = send(&app, LevelFilter::TRACE, format, hostile()).await;
        assert_eq!(response.status(), 200);
        assert!(log.contains("request"), "{format:?}: {log}");
        for secret in SECRETS {
            assert!(
                !log.contains(secret),
                "{format:?}: {secret} is in the log:\n{log}"
            );
        }
        // The id the caller sent is not echoed either.
        let id = response.headers()["x-request-id"].to_str().unwrap();
        assert!(!id.contains("SECRET"), "{id}");
    }
}

#[tokio::test]
async fn a_method_the_caller_made_up_is_logged_as_other() {
    let app = router(Arc::new(Metrics::new()));
    let request = Request::builder()
        .method("SECRET-METHOD")
        .uri("/v1/health")
        .body(Body::empty())
        .unwrap();
    let (_, log) = send(&app, LevelFilter::INFO, Format::Text, request).await;
    assert!(
        log.contains("method=\"OTHER\"") || log.contains("method=OTHER"),
        "{log}"
    );
    assert!(!log.contains("SECRET-METHOD"), "{log}");
}

#[tokio::test]
async fn the_line_names_the_template_the_status_the_latency_the_principal_kind_and_an_id() {
    let app = router(Arc::new(Metrics::new()));
    let (_, log) = send(&app, LevelFilter::INFO, Format::Json, hostile()).await;
    let line: serde_json::Value = serde_json::from_str(log.lines().next().unwrap()).unwrap();
    let fields = &line["fields"];
    assert_eq!(fields["method"], "POST", "{log}");
    assert_eq!(fields["route"], "/v1/files/{file}", "{log}");
    assert_eq!(fields["status"], 200, "{log}");
    assert_eq!(fields["principal"], "agent", "{log}");
    assert!(fields["latency_ms"].is_u64(), "{log}");
    assert!(
        fields["request_id"]
            .as_str()
            .is_some_and(|id| id.len() == 16 && id.bytes().all(|b| b.is_ascii_hexdigit())),
        "{log}"
    );
    // Nothing but these six fields and the message.
    let mut names: Vec<_> = fields
        .as_object()
        .unwrap()
        .keys()
        .map(String::as_str)
        .collect();
    names.sort_unstable();
    assert_eq!(
        names,
        [
            "latency_ms",
            "message",
            "method",
            "principal",
            "request_id",
            "route",
            "status"
        ],
        "{log}"
    );
}

#[tokio::test]
async fn a_request_that_resolved_no_credential_is_anonymous_and_a_person_is_a_person() {
    let app = router(Arc::new(Metrics::new()));
    let health = Request::builder()
        .uri("/v1/health")
        .body(Body::empty())
        .unwrap();
    let (_, log) = send(&app, LevelFilter::INFO, Format::Text, health).await;
    assert!(
        log.contains("principal=\"anonymous\"") || log.contains("principal=anonymous"),
        "{log}"
    );
    let session = Request::builder()
        .uri("/v1/session")
        .body(Body::empty())
        .unwrap();
    let (_, log) = send(&app, LevelFilter::INFO, Format::Text, session).await;
    assert!(
        log.contains("principal=\"person\"") || log.contains("principal=person"),
        "{log}"
    );
}

#[tokio::test]
async fn a_path_no_route_took_is_logged_as_unmatched_and_the_path_is_not_in_the_line() {
    let app = router(Arc::new(Metrics::new()));
    let request = Request::builder()
        .uri("/SECRET-FILE-name-91/../SECRET-QUERY-92?x=SECRET-BODY-95")
        .body(Body::empty())
        .unwrap();
    let (response, log) = send(&app, LevelFilter::INFO, Format::Text, request).await;
    assert_eq!(response.status(), 404);
    assert!(log.contains("unmatched"), "{log}");
    for secret in SECRETS {
        assert!(!log.contains(secret), "{secret}: {log}");
    }
}

#[tokio::test]
async fn the_level_decides_what_is_written() {
    let app = router(Arc::new(Metrics::new()));
    let ok = || {
        Request::builder()
            .uri("/v1/health")
            .body(Body::empty())
            .unwrap()
    };
    let boom = || {
        Request::builder()
            .uri("/v1/boom")
            .body(Body::empty())
            .unwrap()
    };
    let (_, log) = send(&app, LevelFilter::WARN, Format::Text, ok()).await;
    assert!(log.is_empty(), "an answered request is info: {log}");
    let (_, log) = send(&app, LevelFilter::WARN, Format::Text, boom()).await;
    assert!(
        log.contains("WARN") && log.contains("status=500"),
        "a server error is a warning: {log}"
    );
    let (_, log) = send(&app, LevelFilter::OFF, Format::Text, boom()).await;
    assert!(log.is_empty(), "off writes nothing: {log}");
}

#[tokio::test]
async fn the_events_of_a_library_are_not_written_at_any_level() {
    let capture = meldframe_http_observe::Capture::new();
    let _guard = tracing::subscriber::set_default(meldframe_http_observe::subscriber(
        LevelFilter::TRACE,
        Format::Text,
        capture.clone(),
    ));
    tracing::info!(target: "hyper::proto::h1", "SECRET-LIB-HEADER authorization");
    tracing::error!(target: "sqlx::query", "SECRET-LIB-SQL where token = $1");
    tracing::warn!("SECRET-LIB-DEFAULT-TARGET");
    tracing::info!(target: "meldframe::access", "ours");
    let log = capture.text();
    assert!(log.contains("ours"), "{log}");
    assert!(!log.contains("SECRET-LIB"), "{log}");
}

#[tokio::test]
async fn a_request_id_is_64_random_bits_that_say_nothing_of_the_process() {
    let app = router(Arc::new(Metrics::new()));
    let mut seen = std::collections::HashSet::new();
    for _ in 0..200 {
        let request = Request::builder()
            .uri("/v1/health")
            .body(Body::empty())
            .unwrap();
        let (response, _) = send(&app, LevelFilter::OFF, Format::Text, request).await;
        let id = response.headers()["x-request-id"]
            .to_str()
            .unwrap()
            .to_owned();
        // No separator, no counter, no clock: 16 hex digits.
        assert!(
            id.len() == 16 && id.bytes().all(|b| b.is_ascii_hexdigit()),
            "{id}"
        );
        seen.insert(id);
    }
    assert_eq!(seen.len(), 200, "no id repeats");
    // A counter would make the ids of one run a run of nearby numbers.
    let mut numbers: Vec<u64> = seen
        .iter()
        .map(|i| u64::from_str_radix(i, 16).unwrap())
        .collect();
    numbers.sort_unstable();
    let closest = numbers.windows(2).map(|w| w[1] - w[0]).min().unwrap();
    assert!(closest > 1 << 32, "the ids are not a sequence: {closest}");
}
