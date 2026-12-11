//! ADR-0029: a file that is deleted and made again under the same name is a new file. Its ops are numbered above the old
//! file's head (the floor), so a client that kept a number of the old file and missed the delete is told to resync, by the
//! polling route and by the live socket alike, and an `ifSeq` taken from the old file conflicts instead of passing. The
//! whole server on a real socket.

mod mcp_common;
mod principal_world;

use futures_util::{SinkExt, StreamExt};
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

async fn write(h: &Harness, who: &Who, file: &str, key: &str, id: &str) -> (u16, Value) {
    rest(
        h,
        who,
        "POST",
        &format!("/v1/files/{file}/tools/apply_commands"),
        Some(json!({"ops": [op(key, id)]})),
    )
    .await
}

fn seqs_of(page: &Value) -> Vec<u64> {
    page["events"]
        .as_array()
        .map(|e| e.iter().filter_map(|e| e["seq"].as_u64()).collect())
        .unwrap_or_default()
}

async fn changes(h: &Harness, file: &str, after: u64) -> Value {
    let (s, v) = rest(
        h,
        &BEA,
        "GET",
        &format!("/v1/files/{file}/changes?after={after}"),
        None,
    )
    .await;
    assert_eq!(s, 200, "{v}");
    v
}

/// A file `f` whose three ops (1 to 3) were read by an old client, deleted, and made again with two ops: the new file's
/// numbers are 5 and 6 (the floor is 4, one above the old head).
async fn made_again(h: &Harness) {
    for (k, id) in [("a", "n1"), ("b", "n2"), ("c", "n3")] {
        assert_eq!(write(h, &ALL, "f", k, id).await.0, 200);
    }
    let (s, v) = rest(h, &BEA, "DELETE", "/v1/files/f", None).await;
    assert_eq!(s, 200, "{v}");
    for (k, id) in [("a", "n1"), ("d", "n4")] {
        let (s, v) = write(h, &ALL, "f", k, id).await;
        assert_eq!(s, 200, "{v}");
    }
}

#[tokio::test]
async fn the_new_files_ops_are_numbered_above_the_old_head() {
    let h = files_world().await;
    made_again(&h).await;
    let (s, v) = rest(&h, &BEA, "GET", "/v1/files", None).await;
    assert_eq!(s, 200, "{v}");
    assert_eq!(v["files"][0]["seq"], 6, "{v}");
    let page = changes(&h, "f", 4).await;
    assert_eq!(seqs_of(&page), [5, 6], "{page}");
    assert!(page["resync"].is_null(), "{page}");
}

#[tokio::test]
async fn polling_from_a_number_of_the_old_file_is_a_resync_and_never_the_new_files_ops() {
    let h = files_world().await;
    made_again(&h).await;
    for after in [0, 1, 3] {
        let page = changes(&h, "f", after).await;
        assert!(seqs_of(&page).is_empty(), "after {after}: {page}");
        assert_eq!(page["resync"]["afterSeq"], 4, "after {after}: {page}");
        assert_eq!(page["resync"]["latestSeq"], 6, "after {after}: {page}");
        assert_eq!(page["seq"], 6, "after {after}: {page}");
    }
    // At the floor a client reads the new file from its start; at the head it has nothing to read; past it, the marker as before.
    assert_eq!(seqs_of(&changes(&h, "f", 4).await), [5, 6]);
    let head = changes(&h, "f", 6).await;
    assert!(
        seqs_of(&head).is_empty() && head["resync"].is_null(),
        "{head}"
    );
    let past = changes(&h, "f", 9).await;
    assert_eq!(past["resync"]["afterSeq"], 6, "{past}");
}

#[tokio::test]
async fn a_file_made_again_and_still_empty_is_a_resync_from_its_floor() {
    let h = files_world().await;
    for (k, id) in [("a", "n1"), ("b", "n2")] {
        assert_eq!(write(&h, &ALL, "g", k, id).await.0, 200);
    }
    assert_eq!(rest(&h, &BEA, "DELETE", "/v1/files/g", None).await.0, 200);
    let (s, v) = rest(&h, &BEA, "POST", "/v1/files", Some(json!({"file": "g"}))).await;
    assert_eq!(s, 201, "{v}");
    assert_eq!(
        v["file"]["seq"], 3,
        "an empty file made again starts at its floor: {v}"
    );
    for after in [0, 2] {
        let page = changes(&h, "g", after).await;
        assert_eq!(page["resync"]["afterSeq"], 3, "after {after}: {page}");
        assert_eq!(page["resync"]["latestSeq"], 3, "after {after}: {page}");
    }
    let page = changes(&h, "g", 3).await;
    assert!(
        page["resync"].is_null() && seqs_of(&page).is_empty(),
        "{page}"
    );
    // Its first op is the floor plus one.
    let (s, v) = write(&h, &ALL, "g", "z", "n9").await;
    assert_eq!(s, 200, "{v}");
    assert_eq!(v["accepted"][0]["seq"], 4, "{v}");
}

async fn live(h: &Harness, file: &str, after: u64) -> Ws {
    let mut req = format!("ws://{}/v1/live/{file}?after={after}", h.addr)
        .into_client_request()
        .unwrap();
    req.headers_mut().insert(
        "authorization",
        format!("Bearer {}", BEA.token).parse().unwrap(),
    );
    let (mut ws, _) = tokio_tungstenite::connect_async(req).await.unwrap();
    let Some(Ok(Message::Text(hello))) = ws.next().await else {
        panic!("no greeting");
    };
    assert!(hello.as_str().contains("subscribed"), "{hello}");
    ws
}

/// The text frames a socket sends within `wait`.
async fn frames(ws: &mut Ws, wait: Duration) -> Vec<Value> {
    let end = tokio::time::Instant::now() + wait;
    let mut out = Vec::new();
    while let Ok(Some(Ok(m))) = tokio::time::timeout_at(end, ws.next()).await {
        if let Message::Text(t) = m {
            out.push(serde_json::from_str(t.as_str()).unwrap());
        }
    }
    out
}

#[tokio::test]
async fn a_live_socket_resumed_from_a_number_of_the_old_file_is_sent_a_resync_and_no_op() {
    let h = files_world().await;
    made_again(&h).await;
    for after in [0, 1, 3] {
        let mut ws = live(&h, "f", after).await;
        let got = frames(&mut ws, Duration::from_millis(500)).await;
        assert_eq!(got.len(), 1, "after {after}: {got:?}");
        assert_eq!(got[0]["type"], "resync", "after {after}: {got:?}");
        assert_eq!(got[0]["afterSeq"], 4, "after {after}: {got:?}");
        assert_eq!(got[0]["latestSeq"], 6, "after {after}: {got:?}");
    }
    // From the floor the replay is the new file's own ops.
    let mut ws = live(&h, "f", 4).await;
    let got = frames(&mut ws, Duration::from_millis(500)).await;
    let seqs: Vec<u64> = got.iter().filter_map(|f| f["seq"].as_u64()).collect();
    assert_eq!(seqs, [5, 6], "{got:?}");
    assert!(got.iter().all(|f| f["type"] != "resync"), "{got:?}");
    // The stream waits for the client's `subscribe` after a marker, as after any other; an op written meanwhile is not sent.
    let mut stale = live(&h, "f", 3).await;
    let marker = frames(&mut stale, Duration::from_millis(200)).await;
    assert_eq!(marker[0]["type"], "resync", "{marker:?}");
    assert_eq!(write(&h, &ALL, "f", "e", "n5").await.0, 200);
    assert!(
        frames(&mut stale, Duration::from_millis(300))
            .await
            .is_empty(),
        "nothing is sent between the marker and the subscribe"
    );
    // What the app sends after that marker is the marker's own number (`app_file_made_again.rs` drives the real app through
    // it): the replay is the new file from its start, and the stream goes live.
    stale
        .send(Message::text(
            json!({"type": "subscribe", "id": "r1", "room": "f", "sinceSeq": 4}).to_string(),
        ))
        .await
        .unwrap();
    let got = frames(&mut stale, Duration::from_millis(500)).await;
    let seqs: Vec<u64> = got.iter().filter_map(|f| f["seq"].as_u64()).collect();
    assert_eq!(seqs, [5, 6, 7], "{got:?}");
    assert_eq!(write(&h, &ALL, "f", "g", "n6").await.0, 200);
    let got = frames(&mut stale, Duration::from_millis(500)).await;
    assert!(got.iter().any(|f| f["seq"] == 8), "{got:?}");
}

#[tokio::test]
async fn a_subscribe_after_the_marker_from_the_old_number_is_raised_to_the_marker_and_cannot_be_repeated()
 {
    // The socket never starts a subscribe from before the marker (`sinceSeq` is raised to it), so a client that is still at
    // the old number and asks from it is replayed the new file from its floor and meets op 5 with a gap; it cannot ask again,
    // because there is no marker to answer. That is why the app starts the new file at the marker instead of asking from the
    // number it holds, which the server cannot continue.
    let h = files_world().await;
    made_again(&h).await;
    let mut ws = live(&h, "f", 3).await;
    let marker = frames(&mut ws, Duration::from_millis(200)).await;
    assert_eq!(marker[0]["type"], "resync", "{marker:?}");
    ws.send(Message::text(
        json!({"type": "subscribe", "id": "r0", "room": "f", "sinceSeq": 3}).to_string(),
    ))
    .await
    .unwrap();
    let raised = frames(&mut ws, Duration::from_millis(500)).await;
    let seqs: Vec<u64> = raised.iter().filter_map(|f| f["seq"].as_u64()).collect();
    assert_eq!(seqs, [5, 6], "raised to the marker: {raised:?}");
    ws.send(Message::text(
        json!({"type": "subscribe", "id": "r0b", "room": "f", "sinceSeq": 3}).to_string(),
    ))
    .await
    .unwrap();
    let refused = frames(&mut ws, Duration::from_millis(300)).await;
    assert!(
        refused
            .iter()
            .any(|f| f["type"] == "error" && f["code"] == "bad_request"),
        "{refused:?}"
    );
}

#[tokio::test]
async fn an_if_seq_read_from_the_old_file_conflicts_on_the_new_one() {
    let h = files_world().await;
    for (k, id) in [("a", "n1"), ("b", "n2"), ("c", "n3")] {
        assert_eq!(write(&h, &ALL, "f", k, id).await.0, 200);
    }
    assert_eq!(rest(&h, &BEA, "DELETE", "/v1/files/f", None).await.0, 200);
    assert_eq!(write(&h, &ALL, "f", "a", "n1").await.0, 200);
    let guarded = |key: &str, if_seq: u64| {
        json!({"ops": [{"key": key, "ifSeq": if_seq, "command": {"type": "updateNode",
            "id": "n1", "patch": {"name": "renamed"}}}]})
    };
    // The old client read the file at seq 3 and edits the node it saw: the node of the new file is not that node.
    let (s, v) = rest(
        &h,
        &ALL,
        "POST",
        "/v1/files/f/tools/apply_commands",
        Some(guarded("g1", 3)),
    )
    .await;
    assert_eq!((s, code_of(&v)), (409, "conflict"), "{v}");
    // A guard read from the new file passes (the first op of the new file is 5).
    let (s, v) = rest(
        &h,
        &ALL,
        "POST",
        "/v1/files/f/tools/apply_commands",
        Some(guarded("g2", 5)),
    )
    .await;
    assert_eq!(s, 200, "{v}");
}

#[tokio::test]
async fn another_workspaces_file_of_the_same_name_keeps_its_own_numbers() {
    let h = files_world().await;
    for (k, id) in [("a", "n1"), ("b", "n2")] {
        assert_eq!(write(&h, &ALL, "f", k, id).await.0, 200);
    }
    assert_eq!(write(&h, &CY_AGENT, "f", "a", "n1").await.0, 200);
    assert_eq!(rest(&h, &BEA, "DELETE", "/v1/files/f", None).await.0, 200);
    let (s, v) = rest(&h, &CY, "GET", "/v1/files/f/changes?after=0", None).await;
    assert_eq!(s, 200, "{v}");
    assert!(v["resync"].is_null(), "their file was not deleted: {v}");
    assert_eq!(seqs_of(&v), [1], "{v}");
}

/// A file `d` that had three ops, was deleted, and has not been made again: its name is free and its floor is 4.
async fn deleted(h: &Harness, file: &str) {
    for (k, id) in [("a", "n1"), ("b", "n2"), ("c", "n3")] {
        assert_eq!(write(h, &ALL, file, k, id).await.0, 200);
    }
    assert_eq!(
        rest(h, &BEA, "DELETE", &format!("/v1/files/{file}"), None)
            .await
            .0,
        200
    );
}

#[tokio::test]
async fn the_snapshot_of_a_deleted_name_is_the_empty_file_at_its_floor_and_a_name_never_used_is_still_a_404()
 {
    let h = files_world().await;
    deleted(&h, "d").await;
    // A client that reads the name starts from the floor, so the first op it sees is the one above it: no gap, no marker.
    let (s, v) = rest(&h, &BEA, "GET", "/v1/files/d", None).await;
    assert_eq!(s, 200, "{v}");
    assert_eq!(v["seq"], 4, "{v}");
    assert_eq!(v["nodes"].as_array().map(Vec::len), Some(0), "{v}");
    let (s, v) = rest(&h, &BEA, "GET", "/v1/files/never", None).await;
    assert_eq!(s, 404, "a name that never held a file: {v}");
    // The read made nothing: the name is not listed, and the next file made under it is the first of its name from the floor.
    let (s, v) = rest(&h, &BEA, "GET", "/v1/files", None).await;
    assert_eq!(s, 200, "{v}");
    assert_eq!(v["files"].as_array().map(Vec::len), Some(0), "{v}");
}

#[tokio::test]
async fn the_changes_of_a_deleted_name_are_a_resync_below_its_floor_and_nothing_at_it() {
    let h = files_world().await;
    deleted(&h, "d").await;
    let below = changes(&h, "d", 0).await;
    assert_eq!(below["resync"]["afterSeq"], 4, "{below}");
    assert_eq!(below["seq"], 4, "{below}");
    let at = changes(&h, "d", 4).await;
    assert!(at["resync"].is_null() && seqs_of(&at).is_empty(), "{at}");
    assert_eq!(at["seq"], 4, "{at}");
    // The first op of the file made under the name is the floor plus one, and a poller at the floor reads it.
    assert_eq!(
        write(&h, &ALL, "d", "z", "n9").await.1["accepted"][0]["seq"],
        5
    );
    assert_eq!(seqs_of(&changes(&h, "d", 4).await), [5]);
}

#[tokio::test]
async fn an_if_seq_read_from_a_deleted_name_is_its_floor_and_passes_while_one_read_as_0_conflicts()
{
    let h = files_world().await;
    deleted(&h, "d").await;
    let guarded = |key: &str, if_seq: u64| {
        json!({"ops": [{"key": key, "ifSeq": if_seq, "command": {"type": "addNode",
            "node": {"id": "n9", "type": "frame", "name": "n9", "w": 10, "h": 10}}}]})
    };
    // A guard of 0 (the number a 404 read used to give) is one of the file that went.
    let (s, v) = rest(
        &h,
        &ALL,
        "POST",
        "/v1/files/d/tools/apply_commands",
        Some(guarded("g0", 0)),
    )
    .await;
    assert_eq!((s, code_of(&v)), (409, "conflict"), "{v}");
    // What a read of the name says now is the floor, and that passes.
    let (s, v) = rest(
        &h,
        &ALL,
        "POST",
        "/v1/files/d/tools/apply_commands",
        Some(guarded("g4", 4)),
    )
    .await;
    assert_eq!(s, 200, "{v}");
    assert_eq!(v["accepted"][0]["seq"], 5, "{v}");
}

#[tokio::test]
async fn a_live_socket_subscribed_to_a_deleted_name_from_its_floor_is_sent_the_first_op_and_no_marker()
 {
    let h = files_world().await;
    deleted(&h, "d").await;
    let mut ws = live(&h, "d", 4).await;
    assert!(frames(&mut ws, Duration::from_millis(200)).await.is_empty());
    assert_eq!(
        write(&h, &ALL, "d", "z", "n9").await.1["accepted"][0]["seq"],
        5
    );
    let got = frames(&mut ws, Duration::from_millis(500)).await;
    assert!(got.iter().any(|f| f["seq"] == 5), "{got:?}");
    assert!(got.iter().all(|f| f["type"] != "resync"), "{got:?}");
    // From 0 (a copy from before the floor was told) the socket gets the marker at the floor and no op.
    let mut old = live(&h, "d", 0).await;
    let got = frames(&mut old, Duration::from_millis(300)).await;
    assert_eq!(got.len(), 1, "{got:?}");
    assert_eq!(
        (&got[0]["type"], &got[0]["afterSeq"]),
        (&json!("resync"), &json!(4)),
        "{got:?}"
    );
}
