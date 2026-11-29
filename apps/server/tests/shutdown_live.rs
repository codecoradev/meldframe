//! The live socket at a shutdown: every stream is told to go away (close code 1001) so its client reconnects at once
//! and not after the silence limit, the streams of the server are freed, and a client that never reads the close does
//! not keep the server from returning within the grace time.

mod common;
use common::*;
use futures_util::StreamExt;
use std::time::Duration;
use tokio_tungstenite::tungstenite::{Message, protocol::frame::coding::CloseCode};

const GRACE: Duration = Duration::from_secs(2);

async fn serving() -> Env {
    env_with(live_cfg(8, 8), 8, true, |c| c.grace = Some(GRACE)).await
}

/// The close frame of the socket, skipping whatever frames come first.
async fn close_of(ws: &mut Ws) -> Option<tokio_tungstenite::tungstenite::protocol::CloseFrame> {
    let end = tokio::time::Instant::now() + Duration::from_secs(5);
    loop {
        match tokio::time::timeout_at(end, ws.next()).await {
            Ok(Some(Ok(Message::Close(c)))) => return c,
            Ok(Some(Ok(_))) => {}
            other => panic!("the socket ended with no close frame: {other:?}"),
        }
    }
}

#[tokio::test]
async fn every_live_client_receives_a_close_frame_with_code_1001_and_a_reason() {
    let mut e = serving().await;
    let mut a = connect(&e, ALPHA, None).await;
    let mut b = connect(&e, BETA, None).await;
    // Both are live: each has been told it is subscribed.
    assert_eq!(next(&mut a).await["type"], "subscribed");
    assert_eq!(next(&mut b).await["type"], "subscribed");
    e.shutdown.trigger();
    for ws in [&mut a, &mut b] {
        let close = close_of(ws).await.expect("a close frame with a code");
        assert_eq!(close.code, CloseCode::Away);
        assert!(close.reason.contains("shutting down"), "{}", close.reason);
    }
    let open = e.drained.take().unwrap().await.unwrap();
    assert_eq!(open, 0, "both connections ended");
}

#[tokio::test]
async fn the_streams_of_the_server_are_freed_by_the_shutdown() {
    let e = serving().await;
    let mut a = connect(&e, ALPHA, None).await;
    assert_eq!(next(&mut a).await["type"], "subscribed");
    assert_eq!(e.shared.with_server(|s| s.live_stream_count()), 1);
    e.shutdown.trigger();
    close_of(&mut a).await;
    let shared = e.shared.clone();
    eventually("the stream is closed", move || {
        shared.with_server(|s| s.live_stream_count()) == 0
    })
    .await;
}

#[tokio::test]
async fn a_live_client_that_never_reads_does_not_hold_the_server_past_the_grace_time() {
    let mut e = serving().await;
    // The client connects and is then ignored: nothing reads the close frame it is sent.
    let _quiet = connect_small_buffer(&e, ALPHA).await;
    let began = tokio::time::Instant::now();
    e.shutdown.trigger();
    tokio::time::timeout(GRACE + Duration::from_secs(2), e.drained.take().unwrap())
        .await
        .expect("the server returns within the grace time")
        .unwrap();
    assert!(began.elapsed() < GRACE + Duration::from_secs(1));
}

#[tokio::test]
async fn a_client_that_arrives_after_the_shutdown_is_not_served() {
    let mut e = serving().await;
    e.shutdown.trigger();
    e.drained.take().unwrap().await.unwrap();
    assert!(open(&e, ALPHA, "/v1/live/file_a").await.is_err());
}

#[tokio::test]
async fn with_no_shutdown_a_live_client_gets_no_close() {
    let e = serving().await;
    let mut a = connect(&e, ALPHA, None).await;
    assert_eq!(next(&mut a).await["type"], "subscribed");
    // Nothing but a heartbeat may arrive while the shutdown is not triggered; a close frame never does.
    if let Ok(frame) = tokio::time::timeout(Duration::from_millis(300), a.next()).await {
        assert!(matches!(frame, Some(Ok(Message::Text(_)))), "{frame:?}");
    }
    assert!(!e.shutdown.is_triggered());
}
