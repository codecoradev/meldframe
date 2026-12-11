//! ADR-0029: the order of a first op and of a delete. A first op that finds no place (`files_full`) costs the gate nothing, a
//! first op the room refuses leaves no empty file in the list and no place taken, a delete denies what was approved for the
//! file (so a file made again under the name is not hit by it), and a caller who may not delete learns nothing of which files
//! exist. The whole server on a real socket.

mod files_common;
mod mcp_common;
mod principal_world;

use files_common::*;
use mcp_common::*;
use meldframe_principal::Principal;
use principal_world::*;
use serde_json::json;

const LIMIT: usize = 500;

async fn fill(h: &Harness, n: usize) {
    for i in 0..n {
        let (s, v) = make(h, &BEA, &format!("f{i:03}"), None).await;
        assert_eq!(s, 201, "{v}");
    }
}

async fn count(h: &Harness) -> usize {
    let (mut n, mut after) = (0, String::new());
    loop {
        let path = if after.is_empty() {
            "/v1/files?limit=100".to_owned()
        } else {
            format!("/v1/files?limit=100&after={after}")
        };
        let (s, v) = get(h, &BEA, &path).await;
        assert_eq!(s, 200, "{v}");
        n += v["files"].as_array().unwrap().len();
        match v["next"].as_str() {
            Some(next) => after = next.to_owned(),
            None => return n,
        }
    }
}

#[tokio::test]
async fn a_first_op_that_finds_no_place_costs_the_gate_nothing() {
    let h = files_world().await;
    fill(&h, LIMIT).await;
    for i in 0..5 {
        let body = json!({"ops": [{"key": format!("k{i}"), "command": {"type": "addNode",
            "node": {"id": "n", "type": "frame", "name": "N", "w": 10, "h": 10}}}]});
        let (s, v) = rest(
            &h,
            &ALL,
            "POST",
            &format!("/v1/files/new{i}/tools/apply_commands"),
            Some(body),
        )
        .await;
        assert_eq!((s, code_of(&v)), (409, "files_full"), "{v}");
    }
    // The bytes of the refused ops were not counted against the workspace, and no room was opened for them.
    assert_eq!(h.spy.server.ops_storage("ws_1").0, 0);
    let opened = h
        .spy
        .server
        .with_server(|s| s.with_room("ws_1", "new0", |r| r.seq()));
    assert!(opened.is_none(), "no room was opened");
    // The same through MCP, with the same result.
    let c = connect(&h, ALL.token).await;
    let r = call(
        &c,
        "apply_commands",
        json!({"file": "by-mcp", "idempotencyKey": "k", "commands": [frame("a", "A")]}),
    )
    .await;
    assert_eq!(code_of(&r.body), "files_full", "{}", r.body);
    assert_eq!(h.spy.server.ops_storage("ws_1").0, 0);
    assert_eq!(count(&h).await, LIMIT);
}

#[tokio::test]
async fn a_first_op_the_tool_forbids_is_forbidden_before_a_full_workspace_is_told() {
    let h = files_world().await;
    fill(&h, LIMIT).await;
    // A caller who may not call the tool at all is refused before any room is opened, and an op above the tool's tier (a delete
    // of a node that is not there, sent as the first op of a new file) is refused by the tool check inside the room: both come
    // before the place in the workspace, so neither learns that it is full.
    let delete = json!({"ops": [{"key": "k", "command": {"type": "removeNode", "id": "ghost"}}]});
    for who in [&READER, &NOBODY, &ALL, &BEA] {
        let (s, v) = rest(
            &h,
            who,
            "POST",
            "/v1/files/new/tools/apply_commands",
            Some(delete.clone()),
        )
        .await;
        assert_eq!(
            (s, code_of(&v)),
            (403, "forbidden"),
            "{}: the policy comes first: {v}",
            who.name
        );
    }
    // The one that may write is told the truth about the place.
    let body = json!({"ops": [{"key": "k", "command": {"type": "addNode",
        "node": {"id": "n", "type": "frame", "name": "N", "w": 10, "h": 10}}}]});
    let (s, v) = rest(
        &h,
        &ALL,
        "POST",
        "/v1/files/new/tools/apply_commands",
        Some(body),
    )
    .await;
    assert_eq!((s, code_of(&v)), (409, "files_full"), "{v}");
    assert_eq!(count(&h).await, LIMIT);
}

#[tokio::test]
async fn a_first_op_the_room_refuses_leaves_no_file_and_takes_no_place() {
    let h = files_world().await;
    fill(&h, LIMIT - 1).await;
    // An op that cannot apply (a node that is not there), one that depends on a key nobody wrote, and a guard no file passes.
    let bad = [
        json!({"key": "k1", "command": {"type": "updateNode", "id": "ghost", "patch": {"name": "x"}}}),
        json!({"key": "k2", "deps": ["never-written"], "command": {"type": "addNode",
            "node": {"id": "n", "type": "frame", "name": "N", "w": 10, "h": 10}}}),
        json!({"key": "k3", "ifSeq": 99, "command": {"type": "updateNode", "id": "ghost", "patch": {"name": "x"}}}),
    ];
    for op in bad {
        let (s, v) = rest(
            &h,
            &ALL,
            "POST",
            "/v1/files/fresh/tools/apply_commands",
            Some(json!({"ops": [op]})),
        )
        .await;
        assert!(s >= 400, "{s}: {v}");
        assert_eq!(count(&h).await, LIMIT - 1, "no empty file is listed: {v}");
        let (s, _) = rest(&h, &BEA, "GET", "/v1/files/fresh", None).await;
        assert_eq!(s, 404);
    }
    // The one place that is left is still there, for a create and for a good first op.
    write(&h, &ALL, "fresh", "good").await;
    assert_eq!(count(&h).await, LIMIT);
    let (s, v) = make(&h, &BEA, "one-more", None).await;
    assert_eq!((s, code_of(&v)), (409, "files_full"), "{v}");
}

async fn remove_request(h: &Harness, file: &str, key: &str) -> Called {
    let c = connect(h, ALL.token).await;
    call(
        &c,
        "apply_commands",
        json!({"file": file, "idempotencyKey": key, "commands": [{"type": "removeNode", "id": "frame"}]}),
    )
    .await
}

#[tokio::test]
async fn a_delete_denies_what_was_asked_or_approved_for_the_file() {
    let h = files_world().await;
    let owner = Principal::person("ws_1", "user:bea");
    for file in ["stale", "other"] {
        let c = connect(&h, ALL.token).await;
        let r = call(
            &c,
            "apply_commands",
            json!({"file": file, "idempotencyKey": "make", "commands": [frame("frame", "F")]}),
        )
        .await;
        assert!(!r.is_error, "{}", r.body);
    }
    // One approval waits and one was given, both for ops on `stale`; one waits on `other`.
    let waiting = remove_request(&h, "stale", "rm-1").await;
    assert_eq!(
        code_of(&waiting.body),
        "approval_required",
        "{}",
        waiting.body
    );
    let given = remove_request(&h, "stale", "rm-2").await;
    let given_id = given.body["error"]["approvalId"]
        .as_str()
        .unwrap()
        .to_owned();
    h.spy
        .server
        .decide_approval(owner.as_person().unwrap(), &given_id, true)
        .unwrap();
    let elsewhere = remove_request(&h, "other", "rm-1").await;
    assert_eq!(code_of(&elsewhere.body), "approval_required");
    assert_eq!(h.spy.server.pending_approvals("ws_1").len(), 2);
    // The file is deleted: its rows leave the list of what waits, and the one of the other file stays.
    let (s, v) = rest(&h, &BEA, "DELETE", "/v1/files/stale", None).await;
    assert_eq!(s, 200, "{v}");
    let left = h.spy.server.pending_approvals("ws_1");
    assert_eq!(
        left.iter().map(|a| a.file.as_str()).collect::<Vec<_>>(),
        ["other"],
        "{left:?}"
    );
    // The file is made again with a frame of the same id, and the agent sends the very call that was approved: it is not
    // admitted, and the frame is still there.
    let c = connect(&h, ALL.token).await;
    let r = call(
        &c,
        "apply_commands",
        json!({"file": "stale", "idempotencyKey": "make", "commands": [frame("frame", "F")]}),
    )
    .await;
    assert!(!r.is_error, "{}", r.body);
    let again = remove_request(&h, "stale", "rm-2").await;
    assert!(again.is_error, "{}", again.body);
    assert!(
        ["approval_denied", "approval_required"].contains(&code_of(&again.body)),
        "{}",
        again.body
    );
    let nodes = h
        .spy
        .server
        .with_server(|s| s.with_room("ws_1", "stale", |r| r.nodes().len()));
    assert_eq!(nodes, Some(1), "the frame of the new file was not removed");
}

#[tokio::test]
async fn a_caller_who_may_not_delete_is_forbidden_whether_or_not_the_file_exists() {
    let h = files_world().await;
    make(&h, &BEA, "real", None).await;
    for who in [&READER, &EDITOR, &WRITER, &NOBODY] {
        for file in ["real", "imaginary"] {
            let (s, v) = rest(&h, who, "DELETE", &format!("/v1/files/{file}"), None).await;
            assert_eq!(
                (s, code_of(&v)),
                (403, "forbidden"),
                "{} {file}: {v}",
                who.name
            );
        }
    }
    // Callers who may delete (or ask to) learn that a file is not there, as before.
    for who in [&BEA, &ALL] {
        let (s, v) = rest(&h, who, "DELETE", "/v1/files/imaginary", None).await;
        assert_eq!((s, code_of(&v)), (404, "not_found"), "{}: {v}", who.name);
    }
    let (_, v) = get(&h, &BEA, "/v1/files").await;
    assert_eq!(ids(&v), ["real"], "{v}");
    assert!(h.spy.server.pending_approvals("ws_1").is_empty());
}
