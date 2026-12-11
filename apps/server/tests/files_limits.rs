//! ADR-0029: a workspace holds at most 500 files. A file counts once it is made, whether by `create_file`, by `POST /v1/files` or
//! by the first op written to a new name; past the limit each of those is `files_full` (409) and writes nothing, a write to a
//! file that is already there still works, a delete frees a place, and another workspace has its own count.

mod mcp_common;
mod principal_world;

use mcp_common::*;
use principal_world::*;
use serde_json::{Value, json};

const LIMIT: usize = 500;

async fn files_world() -> Harness {
    world_with(Wiring {
        files: true,
        ..Wiring::default()
    })
    .await
}

async fn make(h: &Harness, who: &Who, file: &str) -> (u16, Value) {
    rest(h, who, "POST", "/v1/files", Some(json!({"file": file}))).await
}

async fn write(h: &Harness, who: &Who, file: &str, key: &str) -> (u16, Value) {
    let op = json!({"key": key, "command": {"type": "addNode",
        "node": {"id": key, "type": "frame", "name": key, "w": 10, "h": 10}}});
    rest(
        h,
        who,
        "POST",
        &format!("/v1/files/{file}/tools/apply_commands"),
        Some(json!({"ops": [op]})),
    )
    .await
}

async fn count(h: &Harness, who: &Who) -> usize {
    let (mut n, mut after) = (0, String::new());
    loop {
        let path = if after.is_empty() {
            "/v1/files?limit=100".to_owned()
        } else {
            format!("/v1/files?limit=100&after={after}")
        };
        let (s, v) = rest(h, who, "GET", &path, None).await;
        assert_eq!(s, 200, "{v}");
        n += v["files"].as_array().unwrap().len();
        match v["next"].as_str() {
            Some(next) => after = next.to_owned(),
            None => return n,
        }
    }
}

/// A workspace with `LIMIT` files: the first twenty odd ones are made by a first op and the rest by `POST` (a write opens a
/// room, and a workspace holds at most 32 open rooms until they go idle, which is a limit of the rooms and not of the list).
async fn full() -> Harness {
    let h = files_world().await;
    for i in 0..LIMIT {
        let name = format!("f{i:03}");
        let (s, v) = if i % 2 == 0 || i > 40 {
            make(&h, &BEA, &name).await
        } else {
            write(&h, &ALL, &name, "k").await
        };
        assert!(s == 201 || s == 200, "{name}: {s} {v}");
    }
    h
}

#[tokio::test]
async fn the_501st_file_is_files_full_by_every_way_of_making_one() {
    let h = full().await;
    assert_eq!(count(&h, &BEA).await, LIMIT);
    let (s, v) = make(&h, &BEA, "one-too-many").await;
    assert_eq!((s, code_of(&v)), (409, "files_full"), "{v}");
    // The first op on a new name is a file too.
    let (s, v) = write(&h, &ALL, "also-too-many", "k").await;
    assert_eq!((s, code_of(&v)), (409, "files_full"), "{v}");
    let c = connect(&h, ALL.token).await;
    let r = call(&c, "create_file", json!({"file": "by-tool"})).await;
    assert_eq!(code_of(&r.body), "files_full", "{}", r.body);
    let r = call(
        &c,
        "apply_commands",
        json!({"file": "by-mcp", "idempotencyKey": "k", "commands": [frame("a", "A")]}),
    )
    .await;
    assert_eq!(code_of(&r.body), "files_full", "{}", r.body);
    assert_eq!(count(&h, &BEA).await, LIMIT, "nothing was made");
    let (s, _) = rest(&h, &BEA, "GET", "/v1/files/also-too-many", None).await;
    assert_eq!(s, 404, "and nothing was written under the name");
}

#[tokio::test]
async fn a_full_workspace_still_writes_to_the_files_it_has_and_renames_them() {
    let h = full().await;
    let (s, v) = write(&h, &ALL, "f001", "second").await;
    assert_eq!(s, 200, "{v}");
    assert_eq!(v["accepted"][0]["seq"], 2, "{v}");
    let (s, v) = write(&h, &ALL, "f000", "first-op").await;
    assert_eq!(
        s, 200,
        "a file made by POST takes its first op without a new place: {v}"
    );
    let (s, v) = rest(
        &h,
        &BEA,
        "PATCH",
        "/v1/files/f000",
        Some(json!({"title": "still ok"})),
    )
    .await;
    assert_eq!(s, 200, "{v}");
    assert_eq!(count(&h, &BEA).await, LIMIT);
}

#[tokio::test]
async fn a_delete_frees_a_place_and_another_workspace_has_its_own_count() {
    let h = full().await;
    assert_eq!(
        make(&h, &CY, "mine").await.0,
        201,
        "ws_2 is not full because ws_1 is"
    );
    assert_eq!(write(&h, &CY_AGENT, "mine-too", "k").await.0, 200);
    let (s, v) = rest(&h, &BEA, "DELETE", "/v1/files/f010", None).await;
    assert_eq!(s, 200, "{v}");
    assert_eq!(make(&h, &BEA, "now-it-fits").await.0, 201);
    let (s, v) = make(&h, &BEA, "and-not-again").await;
    assert_eq!((s, code_of(&v)), (409, "files_full"), "{v}");
    assert_eq!(count(&h, &BEA).await, LIMIT);
    assert_eq!(count(&h, &CY).await, 2);
}

#[tokio::test]
async fn many_creates_at_once_never_pass_the_limit() {
    let h = std::sync::Arc::new(files_world().await);
    for i in 0..LIMIT - 4 {
        assert_eq!(make(&h, &BEA, &format!("f{i:03}")).await.0, 201);
    }
    let mut tasks = Vec::new();
    for i in 0..12 {
        let h = h.clone();
        tasks.push(tokio::spawn(async move {
            if i % 2 == 0 {
                make(&h, &BEA, &format!("race{i}")).await
            } else {
                write(&h, &ALL, &format!("race{i}"), "k").await
            }
        }));
    }
    let mut made = 0;
    for t in tasks {
        let (s, v) = t.await.unwrap();
        match (s, code_of(&v)) {
            (200 | 201, _) => made += 1,
            (409, "files_full") | (503, "unavailable") => {}
            other => panic!("{other:?} {v}"),
        }
    }
    assert!(made <= 4, "{made} files were made into 4 places");
    assert_eq!(count(&h, &BEA).await, LIMIT - 4 + made);
}
