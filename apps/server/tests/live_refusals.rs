//! A refused handshake of the live socket says why: the stream cap, the open-file cap of a workspace and a busy
//! handshake each have a code and a message of their own, so a client (and the person who reads its log) can tell a
//! full server from a busy one. Each is a 503 with the usual error body; only the busy one names a time to wait.

mod common;

use common::*;
use serde_json::Value;
use std::sync::atomic::Ordering::SeqCst;
use std::time::Duration;
use tokio_tungstenite::tungstenite::Error;

/// The answer to a handshake that was refused: status, `Retry-After` and the error object of the body.
async fn refused(e: &Env, token: &str, path: &str) -> (u16, Option<String>, Value) {
    let Err(Error::Http(res)) = open(e, token, path).await else {
        panic!("the handshake was not refused");
    };
    let wait = res
        .headers()
        .get("retry-after")
        .map(|v| v.to_str().unwrap().to_owned());
    let body: Value = serde_json::from_slice(res.body().as_deref().unwrap_or_default()).unwrap();
    (res.status().as_u16(), wait, body["error"].clone())
}

#[tokio::test]
async fn the_stream_cap_is_stream_limit_and_names_streams() {
    let e = env(live_cfg(8, 8), 1, false).await;
    let _a = connect(&e, ALPHA, None).await;
    let (status, wait, error) = refused(&e, ALPHA, "/v1/live/file_a").await;
    assert_eq!(status, 503);
    assert_eq!(error["code"], "stream_limit", "{error}");
    assert_eq!(error["retryable"], true);
    let message = error["message"].as_str().unwrap();
    assert!(message.contains("live streams"), "{message}");
    assert_eq!(wait, None, "no time is promised: a connection has to leave");
}

#[tokio::test]
async fn the_open_file_cap_of_a_workspace_is_file_limit_and_names_files() {
    let e = env_with(live_cfg(8, 8), 8, false, |c| c.workspace_rooms = 1).await;
    let _a = connect(&e, ALPHA, None).await;
    let (status, wait, error) = refused(&e, ALPHA, "/v1/live/file_b").await;
    assert_eq!(status, 503);
    assert_eq!(error["code"], "file_limit", "{error}");
    assert_eq!(error["retryable"], true);
    let message = error["message"].as_str().unwrap();
    assert!(message.contains("open files"), "{message}");
    assert_eq!(wait, None);
    // Another workspace has its own share.
    assert!(open(&e, BETA, "/v1/live/file_b").await.is_ok());
}

#[tokio::test]
async fn a_busy_handshake_is_server_busy_and_names_a_time_to_wait() {
    let e = env_with(live_cfg(8, 8), 8, false, |c| c.http.max_per_principal = 1).await;
    let _release = Release(e.hooks.clone());
    // The first handshake waits inside the source and holds the only call place of its principal.
    e.hooks.hold_subscribe.store(true, SeqCst);
    let first = open(&e, ALPHA, "/v1/live/file_a");
    tokio::pin!(first);
    let (status, wait, error) = loop {
        tokio::select! {
            _ = &mut first => panic!("the first handshake finished while it was held"),
            () = tokio::time::sleep(Duration::from_millis(20)) => {
                if e.hooks.held.load(SeqCst) {
                    break refused(&e, ALPHA, "/v1/live/file_b").await;
                }
            }
        }
    };
    assert_eq!(status, 503);
    assert_eq!(error["code"], "server_busy", "{error}");
    assert_eq!(error["retryable"], true);
    let message = error["message"].as_str().unwrap();
    assert!(message.contains("calls"), "{message}");
    assert_eq!(
        wait.as_deref(),
        Some("1"),
        "a retry in a moment can succeed"
    );
}
