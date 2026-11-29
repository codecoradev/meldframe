//! `meldframe_http::serve_with_shutdown`: when the shutdown starts the server stops accepting, calls already in flight
//! finish with their normal answer, sockets are told to go away (close code 1001) and the call returns when the
//! connections have ended or the grace time is over, whichever comes first.

mod http_common;
use futures_util::StreamExt;
use http_common::*;
use meldframe_http::{CappedListener, Shutdown, serve_with_shutdown};
use std::net::SocketAddr;
use std::sync::Arc;
use std::time::Duration;
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::TcpStream;
use tokio::task::JoinHandle;
use tokio_tungstenite::tungstenite::{
    Message, client::IntoClientRequest, protocol::frame::coding::CloseCode,
};

struct Running {
    addr: SocketAddr,
    shutdown: Shutdown,
    served: JoinHandle<usize>,
    fake: Arc<Fake>,
}

async fn start(fake: Arc<Fake>, grace: Duration) -> Running {
    let shutdown = Shutdown::new();
    let mut cfg = config();
    cfg.shutdown = shutdown.clone();
    let tcp = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let addr = tcp.local_addr().unwrap();
    let listener = CappedListener::new(tcp, 100, 100);
    let router = app(fake.clone(), cfg);
    let served = tokio::spawn(serve_with_shutdown(
        listener,
        router,
        Duration::from_secs(30),
        Vec::new(),
        shutdown.clone(),
        grace,
    ));
    Running {
        addr,
        shutdown,
        served,
        fake,
    }
}

/// The request of one `paint` call, sent on a connection that stays open for another request.
fn post_request() -> String {
    let body = r#"{"ops":[{"key":"k1","command":{"type":"removeNode","id":"n1"}}]}"#;
    format!(
        "POST /v1/files/file_a/tools/paint HTTP/1.1\r\nHost: x\r\nAuthorization: Bearer {TOKEN}\r\nContent-Type: application/json\r\nContent-Length: {}\r\n\r\n{body}",
        body.len()
    )
}

async fn read_all(s: &mut TcpStream, limit: Duration) -> Option<String> {
    let mut out = Vec::new();
    tokio::time::timeout(limit, s.read_to_end(&mut out))
        .await
        .ok()?
        .ok()?;
    Some(String::from_utf8_lossy(&out).into_owned())
}

async fn calls_started(fake: &Fake, n: usize) {
    let end = tokio::time::Instant::now() + Duration::from_secs(5);
    while fake.calls() < n {
        assert!(tokio::time::Instant::now() < end, "the call never started");
        tokio::time::sleep(Duration::from_millis(10)).await;
    }
}

async fn ws(addr: SocketAddr, path: &str) -> Ws {
    let mut req = format!("ws://{addr}{path}").into_client_request().unwrap();
    req.headers_mut()
        .insert("authorization", format!("Bearer {TOKEN}").parse().unwrap());
    tokio_tungstenite::connect_async(req).await.unwrap().0
}

type Ws =
    tokio_tungstenite::WebSocketStream<tokio_tungstenite::MaybeTlsStream<tokio::net::TcpStream>>;

#[tokio::test]
async fn a_call_in_flight_when_the_shutdown_starts_finishes_with_its_normal_answer() {
    let r = start(
        Fake::slow(Duration::from_millis(600)),
        Duration::from_secs(5),
    )
    .await;
    let mut s = TcpStream::connect(r.addr).await.unwrap();
    s.write_all(post_request().as_bytes()).await.unwrap();
    calls_started(&r.fake, 1).await;
    r.shutdown.trigger();
    let text = read_all(&mut s, Duration::from_secs(5))
        .await
        .expect("the connection ends after the answer");
    assert!(text.starts_with("HTTP/1.1 200"), "{text}");
    let open = tokio::time::timeout(Duration::from_secs(5), r.served)
        .await
        .expect("the server returns once the call is done")
        .unwrap();
    assert_eq!(open, 0, "nothing was left open");
}

#[tokio::test]
async fn no_new_connection_is_accepted_once_the_shutdown_has_started() {
    // A call that is still running keeps the server draining, so the listener's state is what is tested.
    let r = start(Fake::slow(Duration::from_secs(2)), Duration::from_secs(10)).await;
    let mut s = TcpStream::connect(r.addr).await.unwrap();
    s.write_all(post_request().as_bytes()).await.unwrap();
    calls_started(&r.fake, 1).await;
    r.shutdown.trigger();
    let end = tokio::time::Instant::now() + Duration::from_secs(1);
    loop {
        if TcpStream::connect(r.addr).await.is_err() {
            break;
        }
        assert!(
            tokio::time::Instant::now() < end,
            "still accepting after the shutdown started"
        );
        tokio::time::sleep(Duration::from_millis(20)).await;
    }
    assert!(
        !r.served.is_finished(),
        "the call in flight is still served"
    );
}

#[tokio::test]
async fn an_idle_kept_alive_connection_is_closed_at_once() {
    let r = start(Fake::ok(), Duration::from_secs(5)).await;
    let mut s = TcpStream::connect(r.addr).await.unwrap();
    s.write_all(post_request().as_bytes()).await.unwrap();
    let mut buf = [0u8; 512];
    let n = s.read(&mut buf).await.unwrap();
    assert!(buf[..n].starts_with(b"HTTP/1.1 200"));
    r.shutdown.trigger();
    // The header-read timeout is 30 s: only the shutdown can close it this soon.
    assert!(read_all(&mut s, Duration::from_secs(2)).await.is_some());
    let open = tokio::time::timeout(Duration::from_secs(2), r.served)
        .await
        .unwrap()
        .unwrap();
    assert_eq!(open, 0);
}

#[tokio::test]
async fn the_server_returns_when_the_grace_time_is_over_even_with_a_call_still_running() {
    let grace = Duration::from_millis(400);
    let r = start(Fake::slow(Duration::from_secs(3)), grace).await;
    let mut s = TcpStream::connect(r.addr).await.unwrap();
    s.write_all(post_request().as_bytes()).await.unwrap();
    calls_started(&r.fake, 1).await;
    let began = tokio::time::Instant::now();
    r.shutdown.trigger();
    let open = tokio::time::timeout(Duration::from_secs(2), r.served)
        .await
        .expect("it did not wait for the call")
        .unwrap();
    let took = began.elapsed();
    assert!(took >= grace - Duration::from_millis(50), "{took:?}");
    assert_eq!(open, 1, "one connection was still open");
}

#[tokio::test]
async fn a_submit_socket_is_told_to_go_away_with_code_1001() {
    let r = start(Fake::ok(), Duration::from_secs(5)).await;
    let mut w = ws(r.addr, "/v1/ws").await;
    r.shutdown.trigger();
    let close = loop {
        match tokio::time::timeout(Duration::from_secs(3), w.next()).await {
            Ok(Some(Ok(Message::Close(c)))) => break c,
            Ok(Some(Ok(_))) => {}
            other => panic!("no close frame: {other:?}"),
        }
    };
    let close = close.expect("a close frame with a code");
    assert_eq!(close.code, CloseCode::Away);
    assert!(!close.reason.is_empty());
    let open = tokio::time::timeout(Duration::from_secs(3), r.served)
        .await
        .unwrap()
        .unwrap();
    assert_eq!(open, 0);
}

#[tokio::test]
async fn a_socket_that_never_reads_the_close_does_not_hold_the_server_past_the_grace_time() {
    let grace = Duration::from_millis(800);
    let r = start(Fake::ok(), grace).await;
    // Connected and then ignored: the client never reads, so it never answers the close.
    let _quiet = ws(r.addr, "/v1/ws").await;
    let began = tokio::time::Instant::now();
    r.shutdown.trigger();
    let _ = tokio::time::timeout(grace + Duration::from_secs(2), r.served)
        .await
        .expect("the server returns within the grace time")
        .unwrap();
    assert!(began.elapsed() < grace + Duration::from_secs(1));
}
