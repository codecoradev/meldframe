//! ADR-0029: what a delete does to a file that is open. Its live sockets get the `fileDeleted` frame and close with 4404
//! `file_deleted`, the storage its ops took is given back (with the number asserted), a write after it makes a new, empty file
//! and not the old one, and a delete racing writes leaves a file that is whole or none. The whole server on a real socket.

mod mcp_common;
mod principal_world;

use futures_util::StreamExt;
use mcp_common::*;
use principal_world::*;
use serde_json::{Value, json};
use std::time::Duration;
use tokio_tungstenite::tungstenite::{Message, client::IntoClientRequest};

type Ws =
    tokio_tungstenite::WebSocketStream<tokio_tungstenite::MaybeTlsStream<tokio::net::TcpStream>>;

async fn files_world() -> Harness {
    world_with(Wiring {
        files: true,
        ..Wiring::default()
    })
    .await
}

fn op(key: &str, id: &str) -> Value {
    json!({"key": key, "command": {"type": "addNode",
        "node": {"id": id, "type": "frame", "name": id, "w": 10, "h": 10}}})
}

async fn write(h: &Harness, who: &Who, file: &str, key: &str) -> (u16, Value) {
    rest(
        h,
        who,
        "POST",
        &format!("/v1/files/{file}/tools/apply_commands"),
        Some(json!({"ops": [op(key, &format!("n-{key}"))]})),
    )
    .await
}

async fn files(h: &Harness, who: &Who) -> Vec<Value> {
    let (s, v) = rest(h, who, "GET", "/v1/files", None).await;
    assert_eq!(s, 200, "{v}");
    v["files"].as_array().unwrap().clone()
}

async fn open_live(h: &Harness, who: &Who, file: &str) -> Ws {
    let mut req = format!("ws://{}/v1/live/{file}", h.addr)
        .into_client_request()
        .unwrap();
    req.headers_mut().insert(
        "authorization",
        format!("Bearer {}", who.token).parse().unwrap(),
    );
    let (mut ws, _) = tokio_tungstenite::connect_async(req).await.unwrap();
    let Some(Ok(Message::Text(hello))) = ws.next().await else {
        panic!("no greeting");
    };
    assert!(hello.as_str().contains("subscribed"), "{hello}");
    ws
}

/// The text frames a socket got and how it closed, within `wait`.
async fn until_close(ws: &mut Ws, wait: Duration) -> (Vec<Value>, Option<(u16, String)>) {
    let end = tokio::time::Instant::now() + wait;
    let mut texts = Vec::new();
    loop {
        match tokio::time::timeout_at(end, ws.next()).await {
            Err(_) => return (texts, None),
            Ok(Some(Ok(Message::Close(Some(f))))) => {
                return (texts, Some((f.code.into(), f.reason.to_string())));
            }
            Ok(Some(Ok(Message::Close(None))) | None | Some(Err(_))) => {
                return (texts, Some((0, "closed with no frame".into())));
            }
            Ok(Some(Ok(Message::Text(t)))) => texts.push(serde_json::from_str(t.as_str()).unwrap()),
            Ok(Some(Ok(_))) => {}
        }
    }
}

#[tokio::test]
async fn every_live_socket_of_a_deleted_file_gets_the_frame_and_closes_with_4404() {
    let h = files_world().await;
    assert_eq!(write(&h, &ALL, "doomed", "k1").await.0, 200);
    assert_eq!(write(&h, &ALL, "other", "k1").await.0, 200);
    let mut a = open_live(&h, &BEA, "doomed").await;
    let mut b = open_live(&h, &READER, "doomed").await;
    let mut elsewhere = open_live(&h, &BEA, "other").await;
    // What the stream replays first is the file's one op.
    let (s, v) = rest(&h, &BEA, "DELETE", "/v1/files/doomed", None).await;
    assert_eq!(s, 200, "{v}");
    for ws in [&mut a, &mut b] {
        let (frames, closed) = until_close(ws, Duration::from_secs(3)).await;
        assert_eq!(
            closed,
            Some((4404, "file_deleted".to_owned())),
            "{frames:?}"
        );
        let last = frames.last().expect("frames");
        assert_eq!(last["type"], "fileDeleted", "{frames:?}");
        assert_eq!(last["room"], "doomed", "{frames:?}");
    }
    // A socket of another file is not told and stays open.
    let (frames, closed) = until_close(&mut elsewhere, Duration::from_millis(600)).await;
    assert_eq!(closed, None, "{frames:?}");
    assert!(
        frames.iter().all(|f| f["type"] != "fileDeleted"),
        "{frames:?}"
    );
}

#[tokio::test]
async fn a_socket_of_another_workspaces_file_of_the_same_name_is_not_told() {
    let h = files_world().await;
    assert_eq!(write(&h, &ALL, "same", "k1").await.0, 200);
    assert_eq!(write(&h, &CY_AGENT, "same", "k1").await.0, 200);
    let mut theirs = open_live(&h, &CY, "same").await;
    let (s, _) = rest(&h, &BEA, "DELETE", "/v1/files/same", None).await;
    assert_eq!(s, 200);
    let (frames, closed) = until_close(&mut theirs, Duration::from_millis(600)).await;
    assert_eq!(closed, None, "{frames:?}");
    assert_eq!(files(&h, &CY).await.len(), 1);
}

#[tokio::test]
async fn a_delete_gives_the_storage_back_and_only_that_files() {
    let h = files_world().await;
    for k in ["a1", "a2", "a3"] {
        assert_eq!(write(&h, &ALL, "big", k).await.0, 200);
    }
    assert_eq!(write(&h, &ALL, "small", "b1").await.0, 200);
    let (total, cap) = h.spy.server.ops_storage("ws_1");
    assert!(total > 0 && cap.is_some());
    let (s, v) = rest(&h, &BEA, "DELETE", "/v1/files/small", None).await;
    assert_eq!(s, 200, "{v}");
    let (ops, bytes) = (v["ops"].as_u64().unwrap(), v["bytes"].as_u64().unwrap());
    assert_eq!(ops, 1, "{v}");
    assert!(bytes > 0 && bytes < total, "{v}");
    assert_eq!(h.spy.server.ops_storage("ws_1").0, total - bytes);
    let (s, v) = rest(&h, &BEA, "DELETE", "/v1/files/big", None).await;
    assert_eq!((s, v["ops"].as_u64()), (200, Some(3)), "{v}");
    assert_eq!(
        h.spy.server.ops_storage("ws_1").0,
        0,
        "everything given back"
    );
    // Another workspace's storage was never touched.
    assert_eq!(h.spy.server.ops_storage("ws_2").0, 0);
}

#[tokio::test]
async fn a_write_after_a_delete_makes_a_new_empty_file_not_the_old_one() {
    let h = files_world().await;
    assert_eq!(write(&h, &ALL, "again", "k1").await.0, 200);
    assert_eq!(write(&h, &ALL, "again", "k2").await.0, 200);
    let (s, _) = rest(&h, &BEA, "DELETE", "/v1/files/again", None).await;
    assert_eq!(s, 200);
    assert!(files(&h, &BEA).await.is_empty());
    let (s, v) = rest(&h, &BEA, "GET", "/v1/files/again", None).await;
    // The old file is gone: what is read is an empty file at the floor (one above the old head), where a client that opens
    // the name starts, so that its first op follows its number (ADR-0029).
    assert_eq!(
        (s, &v["nodes"], &v["seq"]),
        (200, &json!([]), &json!(3)),
        "{v}"
    );
    // The same key as before is a new write: the old op does not answer for it.
    let (s, v) = write(&h, &ALL, "again", "k1").await;
    assert_eq!(s, 200, "{v}");
    assert_eq!(v["accepted"][0]["written"], true, "{v}");
    assert_eq!(
        v["accepted"][0]["seq"], 4,
        "above the old head (2), not from 1: {v}"
    );
    let listed = files(&h, &BEA).await;
    assert_eq!(
        (listed.len(), listed[0]["seq"].as_u64()),
        (1, Some(4)),
        "{listed:?}"
    );
}

#[tokio::test]
async fn a_file_that_was_open_and_is_deleted_is_not_read_from_a_stale_room() {
    let h = files_world().await;
    assert_eq!(write(&h, &ALL, "room", "k1").await.0, 200);
    assert!(
        h.spy
            .server
            .with_server(|s| s.with_room("ws_1", "room", |r| r.seq()))
            .is_some()
    );
    let (s, _) = rest(&h, &BEA, "DELETE", "/v1/files/room", None).await;
    assert_eq!(s, 200);
    assert!(
        h.spy
            .server
            .with_server(|s| s.with_room("ws_1", "room", |r| r.seq()))
            .is_none(),
        "the room was closed with the file"
    );
    let c = connect(&h, BEA.token).await;
    let r = call(&c, "get_tree", json!({"file": "room"})).await;
    assert!(!r.is_error, "{}", r.body);
    assert_eq!(
        r.body["nodes"].as_array().map_or(0, Vec::len),
        0,
        "{}",
        r.body
    );
}

#[tokio::test]
async fn a_delete_racing_writes_leaves_a_file_that_is_whole_or_none() {
    let h = std::sync::Arc::new(files_world().await);
    assert_eq!(write(&h, &ALL, "race", "seed").await.0, 200);
    let mut tasks = Vec::new();
    for i in 0..12 {
        let h = h.clone();
        tasks.push(tokio::spawn(async move {
            write(&h, &ALL, "race", &format!("w{i}")).await
        }));
    }
    let deleter = {
        let h = h.clone();
        tokio::spawn(async move { rest(&h, &BEA, "DELETE", "/v1/files/race", None).await.0 })
    };
    for t in tasks {
        // The transport holds a few calls in flight for one caller; one over that is told to try again and writes nothing.
        let (status, body) = t.await.unwrap();
        assert!(
            status == 200 || (status == 503 && code_of(&body) == "unavailable"),
            "{status}: {body}"
        );
    }
    assert_eq!(deleter.await.unwrap(), 200);
    let listed = files(&h, &BEA).await;
    // A file made again after the delete counts from above the old head (ADR-0029), so the log is read from its floor: the
    // marker that a read from 0 gets names it.
    let (s, mut log) = rest(&h, &BEA, "GET", "/v1/files/race/changes?after=0", None).await;
    let floor = log["resync"]["afterSeq"].as_u64().unwrap_or(0);
    if s == 200 && floor > 0 {
        let path = format!("/v1/files/race/changes?after={floor}");
        let (s2, again) = rest(&h, &BEA, "GET", &path, None).await;
        assert_eq!(s2, 200, "{again}");
        log = again;
    }
    let ops = if s == 200 {
        log["events"].as_array().map_or(0, Vec::len)
    } else {
        0
    };
    match listed.as_slice() {
        [] => assert_eq!(ops, 0, "no file, so no ops: {log}"),
        [one] => assert_eq!(
            one["seq"].as_u64().unwrap() as usize,
            floor as usize + ops,
            "the list says what the log holds, above the floor: {one} {log}"
        ),
        more => panic!("one name is one file: {more:?}"),
    }
    // The storage counts what is left, and nothing more.
    let (total, _) = h.spy.server.ops_storage("ws_1");
    assert!(ops > 0 || total == 0, "{total} bytes kept for {ops} ops");
}

#[tokio::test]
async fn deleting_and_making_the_same_name_at_once_ends_with_one_file_or_none() {
    let h = std::sync::Arc::new(files_world().await);
    for round in 0..5 {
        let name = format!("flip{round}");
        let make = |h: std::sync::Arc<Harness>, name: String| {
            tokio::spawn(async move {
                rest(&h, &BEA, "POST", "/v1/files", Some(json!({"file": name})))
                    .await
                    .0
            })
        };
        let (a, b) = (make(h.clone(), name.clone()), make(h.clone(), name.clone()));
        let statuses = [a.await.unwrap(), b.await.unwrap()];
        assert_eq!(
            statuses.iter().filter(|s| **s == 201).count(),
            1,
            "{statuses:?}"
        );
        assert_eq!(
            statuses.iter().filter(|s| **s == 409).count(),
            1,
            "{statuses:?}"
        );
        let (s, _) = rest(&h, &BEA, "DELETE", &format!("/v1/files/{name}"), None).await;
        assert_eq!(s, 200);
    }
    assert!(files(&h, &BEA).await.is_empty());
}
