//! The counters: what the request path counts, how it is written, and the listener that serves it.

mod common;

use axum::body::Body;
use axum::http::Request;
use common::{router, send};
use meldframe_http_observe::{Format, Metrics, Snapshot, Source, serve};
use std::sync::Arc;
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tracing::level_filters::LevelFilter;

#[tokio::test]
async fn requests_are_counted_by_template_and_status_class_and_a_429_is_counted_apart() {
    let metrics = Arc::new(Metrics::new());
    let app = router(metrics.clone());
    for uri in [
        "/v1/health",
        "/v1/health",
        "/v1/boom",
        "/v1/slow",
        "/SECRET-FILE-name-91?token=SECRET-QUERY-92",
    ] {
        let request = Request::builder().uri(uri).body(Body::empty()).unwrap();
        send(&app, LevelFilter::OFF, Format::Text, request).await;
    }
    let text = metrics.render(Snapshot::default());
    assert!(
        text.contains("meldframe_http_requests_total{route=\"/v1/health\",status_class=\"2xx\"} 2"),
        "{text}"
    );
    assert!(
        text.contains("route=\"/v1/boom\",status_class=\"5xx\"} 1"),
        "{text}"
    );
    assert!(
        text.contains("route=\"/v1/slow\",status_class=\"4xx\"} 1"),
        "{text}"
    );
    assert!(
        text.contains("route=\"unmatched\",status_class=\"4xx\"} 1"),
        "{text}"
    );
    assert!(
        text.contains("meldframe_http_rate_limited_total 1"),
        "{text}"
    );
    assert!(
        !text.contains("SECRET"),
        "a path or a query is never a label: {text}"
    );
}

#[test]
fn the_snapshot_is_written_as_gauges_and_a_counter() {
    let text = Metrics::new().render(Snapshot {
        live_streams: 3,
        ops_applied: 41,
        approvals_pending: 2,
        open_rooms: 5,
    });
    for line in [
        "meldframe_live_streams 3",
        "meldframe_ops_applied_total 41",
        "meldframe_approvals_pending 2",
        "meldframe_open_rooms 5",
    ] {
        assert!(text.lines().any(|l| l == line), "{line}: {text}");
    }
    assert!(text.contains("# TYPE meldframe_live_streams gauge"));
    assert!(text.contains("# TYPE meldframe_ops_applied_total counter"));
}

#[test]
fn the_number_of_routes_counted_apart_is_bounded() {
    let metrics = Metrics::new();
    for i in 0..1_000 {
        metrics.request(&format!("/route/{i}"), 200);
    }
    let text = metrics.render(Snapshot::default());
    let series = text
        .lines()
        .filter(|l| l.starts_with("meldframe_http_requests_total{"))
        .count();
    assert!(series <= 129, "{series}");
    assert!(
        text.contains("route=\"other\""),
        "the rest is counted under one name"
    );
}

#[test]
fn a_label_value_with_a_quote_or_a_line_break_cannot_break_a_line() {
    let metrics = Metrics::new();
    metrics.request("/a\"b\nc\\d", 200);
    let text = metrics.render(Snapshot::default());
    assert!(text.contains(r#"route="/a\"b\nc\\d""#), "{text}");
}

async fn get(addr: std::net::SocketAddr, method: &str, path: &str) -> String {
    let mut stream = tokio::net::TcpStream::connect(addr).await.unwrap();
    stream
        .write_all(
            format!("{method} {path} HTTP/1.1\r\nHost: x\r\nConnection: close\r\n\r\n").as_bytes(),
        )
        .await
        .unwrap();
    let mut out = String::new();
    stream.read_to_string(&mut out).await.unwrap();
    out
}

#[tokio::test]
async fn the_listener_serves_the_text_on_metrics_and_nothing_else() {
    let metrics = Arc::new(Metrics::new());
    metrics.request("/v1/health", 200);
    let source: Source = Arc::new(|| Snapshot {
        live_streams: 7,
        ..Snapshot::default()
    });
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let addr = listener.local_addr().unwrap();
    let task = tokio::spawn(serve(listener, metrics, source));

    let ok = get(addr, "GET", "/metrics").await;
    assert!(ok.starts_with("HTTP/1.1 200"), "{ok}");
    assert!(
        ok.to_ascii_lowercase()
            .contains("content-type: text/plain; version=0.0.4"),
        "{ok}"
    );
    assert!(ok.contains("meldframe_live_streams 7"), "{ok}");
    assert!(ok.contains("route=\"/v1/health\""), "{ok}");

    assert!(get(addr, "GET", "/").await.starts_with("HTTP/1.1 404"));
    assert!(
        get(addr, "GET", "/v1/health")
            .await
            .starts_with("HTTP/1.1 404")
    );
    assert!(
        get(addr, "POST", "/metrics")
            .await
            .starts_with("HTTP/1.1 405")
    );
    task.abort();
}
