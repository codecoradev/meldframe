//! A live client that stops reading is dropped after `ws_send_timeout`. One that reads again while the close frame
//! is still being sent is told why: code 1013 and an English reason, where a browser would show 1005 for a plain
//! close. One that reads only after it was dropped cannot be told: the close frame had no room to go, and the
//! stream ends without it (a browser reports 1006). `docs/operations.md` lists that as a limit that stays.

mod common;
use common::*;
use futures_util::StreamExt;
use std::time::Duration;
use tokio_tungstenite::tungstenite::{Message, protocol::frame::coding::CloseCode};

const SEND_TIMEOUT: Duration = Duration::from_secs(2);

/// A server whose client has stopped reading: the socket buffers are full and a frame is stuck half sent.
async fn stalled() -> (Env, Ws) {
    let e = env_with(live_cfg(64, 1024), 8, true, |c| {
        c.http.ws_send_timeout = SEND_TIMEOUT;
    })
    .await;
    let mut slow = connect_small_buffer(&e, ALPHA).await;
    assert_eq!(next(&mut slow).await["type"], "subscribed");
    // Events that nobody reads (the socket buffers hold less than about 19 MB).
    let big = "x".repeat(19_000);
    for batch in 0..25 {
        let ops = (1..=40).map(|i| add_text(batch * 40 + i, &big)).collect();
        assert_eq!(rest_ops(&e, ALPHA, ops).await, 200, "writers go on");
    }
    (e, slow)
}

/// How the socket ends: `Some(close)` when a close frame came (its code and reason, if it had any), `None` when
/// the stream just ended; and how many frames came before.
async fn end_of(
    ws: &mut Ws,
) -> (
    Option<Option<tokio_tungstenite::tungstenite::protocol::CloseFrame>>,
    usize,
) {
    let end = tokio::time::Instant::now() + Duration::from_secs(10);
    let mut frames = 0;
    loop {
        match tokio::time::timeout_at(end, ws.next()).await {
            Ok(Some(Ok(Message::Close(c)))) => return (Some(c), frames),
            Ok(Some(Ok(_))) => frames += 1,
            Ok(None | Some(Err(_))) => return (None, frames),
            Err(_) => panic!("the socket neither closed nor failed in 10 s"),
        }
    }
}

#[tokio::test]
async fn a_client_that_reads_again_in_time_gets_a_close_frame_with_1013_and_a_reason() {
    let (e, mut slow) = stalled().await;
    // The stuck send times out after one `SEND_TIMEOUT`; the close frame then has another one to get through,
    // and the client starts reading in the middle of it.
    tokio::time::sleep(SEND_TIMEOUT + SEND_TIMEOUT / 2).await;
    let (close, frames) = end_of(&mut slow).await;
    assert!(frames > 0, "the frames already in flight were read");
    let close = close.expect("a close frame").expect("with a code");
    assert_eq!(close.code, CloseCode::Again);
    assert!(close.reason.contains("did not read"), "{}", close.reason);
    let shared = e.shared.clone();
    eventually("the stream of the slow client is freed", move || {
        shared.with_server(|s| s.live_stream_count()) == 0
    })
    .await;
}

#[tokio::test]
async fn a_client_that_reads_only_after_it_was_dropped_sees_no_close_frame() {
    let (e, mut slow) = stalled().await;
    let shared = e.shared.clone();
    eventually_within("the slow client is dropped", SEND_TIMEOUT * 4, move || {
        shared.with_server(|s| s.live_stream_count()) == 0
    })
    .await;
    // The kernel still holds what was sent; the close frame was never sent, because its place was taken.
    let (close, frames) = end_of(&mut slow).await;
    assert!(frames > 0);
    assert_eq!(close, None, "no close frame reached the client");
}
