//! The counters: what the request path counts, how it is written, and the listener that serves it.

mod common;

use axum::body::Body;
use axum::http::Request;
use common::{router, send};
use meldframe_http_observe::{Format, Limits, Metrics, Snapshot, Source, serve, serve_with};
use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::time::Duration;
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
    // HEAD is not served either: the answer is the same 405, and it says what is allowed.
    let head = get(addr, "HEAD", "/metrics").await;
    assert!(head.starts_with("HTTP/1.1 405"), "{head}");
    assert!(head.to_ascii_lowercase().contains("allow: get"), "{head}");
    task.abort();
}

/// A listener on a port the system picks, with a source that counts how often the server is asked.
async fn counted(
    limits: Limits,
) -> (
    std::net::SocketAddr,
    Arc<AtomicUsize>,
    tokio::task::JoinHandle<()>,
) {
    let asked = Arc::new(AtomicUsize::new(0));
    let counter = asked.clone();
    let source: Source = Arc::new(move || {
        counter.fetch_add(1, Ordering::SeqCst);
        Snapshot::default()
    });
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let addr = listener.local_addr().unwrap();
    let task = tokio::spawn(async move {
        let _ = serve_with(listener, Arc::new(Metrics::new()), source, limits).await;
    });
    (addr, asked, task)
}

#[test]
fn the_defaults_are_eight_connections_five_seconds_and_one_second_of_cache() {
    let l = Limits::default();
    assert_eq!(l.max_connections, 8);
    assert_eq!(l.lifetime, Duration::from_secs(5));
    assert_eq!(l.cache, Duration::from_secs(1));
}

#[tokio::test]
async fn a_burst_of_scrapes_asks_the_server_once_and_a_later_one_asks_again() {
    let limits = Limits {
        cache: Duration::from_millis(400),
        ..Limits::default()
    };
    let (addr, asked, task) = counted(limits).await;
    // Sequential, and then at the same time: one answer for all of them.
    for _ in 0..20 {
        assert!(
            get(addr, "GET", "/metrics")
                .await
                .starts_with("HTTP/1.1 200")
        );
    }
    let burst: Vec<_> = (0..8)
        .map(|_| tokio::spawn(async move { get(addr, "GET", "/metrics").await }))
        .collect();
    for b in burst {
        assert!(b.await.unwrap().starts_with("HTTP/1.1 200"));
    }
    assert_eq!(
        asked.load(Ordering::SeqCst),
        1,
        "the server's lock is taken once"
    );
    tokio::time::sleep(Duration::from_millis(500)).await;
    assert!(
        get(addr, "GET", "/metrics")
            .await
            .starts_with("HTTP/1.1 200")
    );
    assert_eq!(
        asked.load(Ordering::SeqCst),
        2,
        "and again when the answer is old"
    );
    task.abort();
}

#[tokio::test]
async fn the_ninth_connection_is_closed_and_a_freed_slot_serves_again() {
    let (addr, _, task) = counted(Limits::default()).await;
    // Eight connections that say nothing hold the eight slots.
    let mut held = Vec::new();
    for _ in 0..8 {
        held.push(tokio::net::TcpStream::connect(addr).await.unwrap());
    }
    // Let the listener accept them all before the ninth arrives.
    tokio::time::sleep(Duration::from_millis(100)).await;
    let mut ninth = tokio::net::TcpStream::connect(addr).await.unwrap();
    let _ = ninth
        .write_all(b"GET /metrics HTTP/1.1\r\nHost: x\r\nConnection: close\r\n\r\n")
        .await;
    let mut out = String::new();
    let read = tokio::time::timeout(Duration::from_secs(2), ninth.read_to_string(&mut out)).await;
    assert!(
        read.is_ok(),
        "the ninth is closed at once, not left waiting"
    );
    assert!(
        !out.starts_with("HTTP/1.1 200"),
        "the ninth is not served: {out}"
    );
    // One slot freed: the next connection is served.
    drop(held.pop());
    tokio::time::sleep(Duration::from_millis(100)).await;
    assert!(
        get(addr, "GET", "/metrics")
            .await
            .starts_with("HTTP/1.1 200")
    );
    task.abort();
}

#[tokio::test]
async fn a_connection_that_stalls_is_cut_and_its_slot_comes_back() {
    let limits = Limits {
        max_connections: 1,
        lifetime: Duration::from_millis(300),
        ..Limits::default()
    };
    let (addr, _, task) = counted(limits).await;
    // Half a request line, and then nothing.
    let mut slow = tokio::net::TcpStream::connect(addr).await.unwrap();
    slow.write_all(b"GET /metr").await.unwrap();
    let mut out = Vec::new();
    let read = tokio::time::timeout(Duration::from_secs(3), slow.read_to_end(&mut out)).await;
    assert!(read.is_ok(), "the stalled connection is cut by the server");
    // The one slot is free again.
    assert!(
        get(addr, "GET", "/metrics")
            .await
            .starts_with("HTTP/1.1 200")
    );
    task.abort();
}
