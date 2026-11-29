//! A cap on open connections: a connection over the cap, or over the share of its address, is answered with a short
//! JSON refusal and closed, and holds no place.

mod http_common;
use axum::serve::ListenerExt;
use http_common::*;
use meldframe_http::CappedListener;
use std::net::SocketAddr;
use std::time::Duration;
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::TcpStream;

/// Everything the server sends until it closes the connection, within `wait`.
async fn until_closed(s: &mut TcpStream, wait: Duration) -> String {
    let mut all = Vec::new();
    let mut buf = [0u8; 512];
    let end = tokio::time::Instant::now() + wait;
    loop {
        match tokio::time::timeout_at(end, s.read(&mut buf)).await {
            Ok(Ok(0)) | Ok(Err(_)) => break,
            Ok(Ok(n)) => all.extend_from_slice(&buf[..n]),
            Err(_) => panic!("the connection was not closed within {wait:?}: {all:?}"),
        }
    }
    String::from_utf8_lossy(&all).into_owned()
}

fn body_of(answer: &str) -> serde_json::Value {
    let (_, body) = answer.split_once("\r\n\r\n").expect("a header and a body");
    serde_json::from_str(body).expect("a JSON body")
}

#[tokio::test]
async fn a_connection_over_the_cap_is_answered_503_and_closed_before_its_request_is_read() {
    let tcp = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let addr = tcp.local_addr().unwrap();
    let listener = CappedListener::new(tcp, 1, 10).tap_io(|_| {});
    let router = app(Fake::ok(), config()).into_make_service_with_connect_info::<SocketAddr>();
    tokio::spawn(async move { axum::serve(listener, router).await.unwrap() });

    let first = TcpStream::connect(addr).await.unwrap();
    tokio::time::sleep(Duration::from_millis(100)).await;
    // The client sends nothing: the answer does not wait for a request.
    let mut second = TcpStream::connect(addr).await.unwrap();
    let answer = until_closed(&mut second, Duration::from_secs(2)).await;
    assert!(answer.starts_with("HTTP/1.1 503 "), "{answer}");
    assert!(
        answer.to_ascii_lowercase().contains("retry-after: 1\r\n"),
        "{answer}"
    );
    let error = &body_of(&answer)["error"];
    assert_eq!(error["code"], "connections_full", "{answer}");
    assert_eq!(error["retryable"], true);
    // The first connection kept its place, and a client is served again once it leaves.
    drop(first);
    tokio::time::sleep(Duration::from_millis(100)).await;
    let mut third = TcpStream::connect(addr).await.unwrap();
    third
        .write_all(b"GET /v1/ws HTTP/1.1\r\nHost: x\r\nConnection: close\r\n\r\n")
        .await
        .unwrap();
    let answer = until_closed(&mut third, Duration::from_secs(3)).await;
    assert!(
        answer.starts_with("HTTP/1.1 ") && !answer.contains("connections_full"),
        "served once a slot was free: {answer}"
    );
}

#[tokio::test]
async fn refused_connections_hold_no_place_even_in_a_crowd() {
    let tcp = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let addr = tcp.local_addr().unwrap();
    let listener = CappedListener::new(tcp, 1, 1_000).tap_io(|_| {});
    let router = app(Fake::ok(), config()).into_make_service_with_connect_info::<SocketAddr>();
    tokio::spawn(async move { axum::serve(listener, router).await.unwrap() });

    let first = TcpStream::connect(addr).await.unwrap();
    tokio::time::sleep(Duration::from_millis(100)).await;
    // Many clients at once, some silent and some with a request: each gets the refusal.
    let mut crowd = Vec::new();
    for i in 0..200 {
        let mut c = TcpStream::connect(addr).await.unwrap();
        if i % 2 == 0 {
            c.write_all(b"GET /v1/ws HTTP/1.1\r\nHost: x\r\n\r\n")
                .await
                .unwrap();
        }
        crowd.push(c);
    }
    for c in &mut crowd {
        let answer = until_closed(c, Duration::from_secs(5)).await;
        assert!(answer.starts_with("HTTP/1.1 503 "), "{answer}");
    }
    drop(crowd);
    // Nothing the crowd did took the place or left one held: the first connection leaving frees exactly one.
    drop(first);
    tokio::time::sleep(Duration::from_millis(100)).await;
    let mut again = TcpStream::connect(addr).await.unwrap();
    again
        .write_all(b"GET /v1/ws HTTP/1.1\r\nHost: x\r\nConnection: close\r\n\r\n")
        .await
        .unwrap();
    let answer = until_closed(&mut again, Duration::from_secs(3)).await;
    assert!(!answer.contains("connections_full"), "{answer}");
}

#[tokio::test]
async fn one_address_cannot_hold_more_than_its_share_of_connections() {
    let tcp = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let addr = tcp.local_addr().unwrap();
    let listener = CappedListener::new(tcp, 100, 2).tap_io(|_| {});
    let router = app(Fake::ok(), config()).into_make_service_with_connect_info::<SocketAddr>();
    tokio::spawn(async move { axum::serve(listener, router).await.unwrap() });

    let a = TcpStream::connect(addr).await.unwrap();
    let b = TcpStream::connect(addr).await.unwrap();
    tokio::time::sleep(Duration::from_millis(100)).await;
    let mut third = TcpStream::connect(addr).await.unwrap();
    let answer = until_closed(&mut third, Duration::from_secs(2)).await;
    assert!(answer.starts_with("HTTP/1.1 429 "), "{answer}");
    let error = &body_of(&answer)["error"];
    assert_eq!(error["code"], "connections_per_address", "{answer}");
    assert_eq!(error["retryable"], true);
    drop(a);
    tokio::time::sleep(Duration::from_millis(100)).await;
    let mut again = TcpStream::connect(addr).await.unwrap();
    again
        .write_all(b"GET /v1/ws HTTP/1.1\r\nHost: x\r\nConnection: close\r\n\r\n")
        .await
        .unwrap();
    let n = tokio::time::timeout(Duration::from_secs(2), again.read(&mut [0u8; 64]))
        .await
        .unwrap()
        .unwrap();
    assert!(n > 0, "a slot was free again");
    drop(b);
}
