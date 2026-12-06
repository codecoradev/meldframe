//! ADR-0022, slice 15a: the delete of a frame, end to end for both kinds, over REST, MCP and the WebSocket. A person's
//! delete sent alone is `Auto` and is written; an agent's is `Ask` and waits for a person's answer (a delete of a frame
//! with content is never a small one); an agent whose cap lacks the Delete tier is refused outright and is never
//! asked; a delete sent with other ops is refused for both kinds; and an agent cannot answer an approval.

mod mcp_common;
mod principal_world;

use futures_util::{SinkExt, StreamExt};
use mcp_common::*;
use meldframe_principal::Principal;
use principal_world::*;
use serde_json::{Value, json};
use tokio_tungstenite::tungstenite::{Message, client::IntoClientRequest};

/// A file with a frame `hero` that holds a text, so that deleting it is not a small delete.
async fn seeded(file: &str) -> (Harness, String) {
    let h = world().await;
    let file = file.to_owned();
    let c = connect(&h, ALL.token).await;
    let r = call(
        &c,
        "apply_commands",
        json!({"file": file, "idempotencyKey": "seed",
               "commands": [frame("hero", "Hero"), text("title", "hero", "hi")]}),
    )
    .await;
    assert!(!r.is_error, "{}", r.body);
    (h, file)
}

fn remove(id: &str) -> Value {
    json!({"type": "removeNode", "id": id})
}

fn nodes(h: &Harness, file: &str) -> Option<usize> {
    h.spy
        .server
        .with_server(|s| s.with_room("ws_1", file, |r| r.nodes().len()))
}

/// What a delete of `hero` sent alone gets over REST.
async fn rest_delete(h: &Harness, who: &Who, file: &str, key: &str) -> (u16, Value) {
    let body = json!({"ops": [{"key": key, "command": remove("hero")}]});
    rest(
        h,
        who,
        "POST",
        &format!("/v1/files/{file}/tools/apply_commands"),
        Some(body),
    )
    .await
}

async fn mcp_delete(h: &Harness, who: &Who, file: &str, key: &str) -> Called {
    let c = connect(h, who.token).await;
    call(
        &c,
        "apply_commands",
        json!({"file": file, "idempotencyKey": key, "commands": [remove("hero")]}),
    )
    .await
}

type Ws =
    tokio_tungstenite::WebSocketStream<tokio_tungstenite::MaybeTlsStream<tokio::net::TcpStream>>;

async fn ws_delete(h: &Harness, who: &Who, file: &str, key: &str) -> Value {
    let mut req = format!("ws://{}/v1/ws", h.addr)
        .into_client_request()
        .unwrap();
    req.headers_mut().insert(
        "authorization",
        format!("Bearer {}", who.token).parse().unwrap(),
    );
    let (mut ws, _): (Ws, _) = tokio_tungstenite::connect_async(req).await.unwrap();
    let ops = json!([{"key": key, "command": remove("hero")}]);
    let frame = json!({"id": "1", "tool": "apply_commands", "file": file, "ops": ops});
    ws.send(Message::text(frame.to_string())).await.unwrap();
    loop {
        match ws.next().await.unwrap().unwrap() {
            Message::Text(t) => return serde_json::from_str(t.as_str()).unwrap(),
            Message::Ping(_) | Message::Pong(_) => {}
            other => panic!("unexpected {other:?}"),
        }
    }
}

#[tokio::test]
async fn a_persons_delete_of_a_frame_sent_alone_is_written_over_rest() {
    let (h, file) = seeded("f").await;
    assert_eq!(nodes(&h, &file), Some(2));
    let (status, v) = rest_delete(&h, &BEA, &file, "del-1").await;
    assert_eq!(status, 200, "{v}");
    assert_eq!(v["accepted"][0]["written"], true, "{v}");
    assert_eq!(
        nodes(&h, &file),
        Some(0),
        "the frame and what it held are gone"
    );
    assert!(
        h.spy.server.pending_approvals("ws_1").is_empty(),
        "nobody was asked"
    );
}

#[tokio::test]
async fn a_persons_delete_of_a_frame_sent_alone_is_written_over_mcp() {
    let (h, file) = seeded("f").await;
    let r = mcp_delete(&h, &BEA, &file, "del-1").await;
    assert!(!r.is_error, "{}", r.body);
    assert_eq!(nodes(&h, &file), Some(0));
    assert!(h.spy.server.pending_approvals("ws_1").is_empty());
}

#[tokio::test]
async fn a_persons_delete_of_a_frame_sent_alone_is_written_over_the_websocket() {
    let (h, file) = seeded("f").await;
    let v = ws_delete(&h, &BEA, &file, "del-1").await;
    assert_eq!(v["status"], 200, "{v}");
    assert_eq!(v["accepted"][0]["written"], true, "{v}");
    assert_eq!(nodes(&h, &file), Some(0));
    assert!(h.spy.server.pending_approvals("ws_1").is_empty());
}

#[tokio::test]
async fn an_agents_delete_of_a_frame_is_asked_and_writes_nothing_on_every_transport() {
    let (h, file) = seeded("f").await;
    let (status, v) = rest_delete(&h, &ALL, &file, "del-rest").await;
    assert_eq!((status, code_of(&v)), (403, "approval_required"), "{v}");
    let id = v["error"]["approvalId"]
        .as_str()
        .expect("an approval id")
        .to_owned();
    let r = mcp_delete(&h, &ALL, &file, "del-rest").await;
    assert_eq!(code_of(&r.body), "approval_required", "{}", r.body);
    let v = ws_delete(&h, &ALL, &file, "del-rest").await;
    assert_eq!(v["error"]["code"], "approval_required", "{v}");
    assert_eq!(
        nodes(&h, &file),
        Some(2),
        "nothing was deleted while it waits"
    );
    // REST and the socket send the key as it is, so the same call asked again is the same approval; MCP makes its op
    // keys from the call's key, so its call is an approval of its own.
    assert_eq!(v["error"]["approvalId"], json!(id), "{v}");
    let pending = h.spy.server.pending_approvals("ws_1");
    assert_eq!(pending.len(), 2, "{pending:?}");
    assert!(
        pending
            .iter()
            .all(|a| a.actor == "agent:all" && a.node_id == "hero")
    );
}

/// Only a person answers: an agent's `decide_approval` is refused, and the delete stays asked. Once a person said yes,
/// the agent's same call is admitted once.
#[tokio::test]
async fn only_a_person_answers_an_agents_delete() {
    let (h, file) = seeded("f").await;
    let (_, v) = rest_delete(&h, &ALL, &file, "del-1").await;
    let id = v["error"]["approvalId"].as_str().unwrap().to_owned();
    let agent = Principal::new("ws_1", "agent:all");
    // An agent has no `PersonRef` to answer with, whatever its actor says.
    assert!(agent.as_person().is_none(), "an agent answered");
    let (status, v) = rest_delete(&h, &ALL, &file, "del-1").await;
    assert_eq!((status, code_of(&v)), (403, "approval_required"), "{v}");
    assert_eq!(nodes(&h, &file), Some(2));
    let owner = Principal::person("ws_1", "user:bea");
    h.spy
        .server
        .decide_approval(owner.as_person().unwrap(), &id, true)
        .unwrap();
    let (status, v) = rest_delete(&h, &ALL, &file, "del-1").await;
    assert_eq!(status, 200, "{v}");
    assert_eq!(nodes(&h, &file), Some(0));
    // The answer was spent: a second frame needs a new one.
    let c = connect(&h, ALL.token).await;
    let r = call(
        &c,
        "apply_commands",
        json!({"file": file, "idempotencyKey": "again",
        "commands": [frame("hero", "Hero"), text("title", "hero", "hi")]}),
    )
    .await;
    assert!(!r.is_error, "{}", r.body);
    let (status, v) = rest_delete(&h, &ALL, &file, "del-2").await;
    assert_eq!((status, code_of(&v)), (403, "approval_required"), "{v}");
}

/// An agent whose credential lacks the Delete tier (or the Change tier of the tool) is refused outright: no approval
/// is opened, because no person's answer could let it through.
#[tokio::test]
async fn an_agent_over_its_cap_is_refused_and_never_asked() {
    for who in [&EDITOR, &READER, &NOBODY] {
        let (h, file) = seeded("f").await;
        let (status, v) = rest_delete(&h, who, &file, "del-1").await;
        assert_eq!(
            (status, code_of(&v)),
            (403, "forbidden"),
            "{}: {v}",
            who.name
        );
        let r = mcp_delete(&h, who, &file, "del-2").await;
        assert_eq!(code_of(&r.body), "forbidden", "{}: {}", who.name, r.body);
        let v = ws_delete(&h, who, &file, "del-3").await;
        assert_eq!(v["error"]["code"], "forbidden", "{}: {v}", who.name);
        assert_eq!(nodes(&h, &file), Some(2), "{} deleted", who.name);
        assert!(
            h.spy.server.pending_approvals("ws_1").is_empty(),
            "{} opened an approval",
            who.name
        );
    }
}

/// A delete sent with other ops is not a lone delete: the tool's tier is Change, so it is refused for a person and for
/// an agent alike (a person's `Ask` is `Auto` only for the delete the gate sees alone).
#[tokio::test]
async fn a_delete_sent_with_other_ops_is_refused_for_both_kinds() {
    for who in [&BEA, &ALL] {
        let (h, file) = seeded("f").await;
        let c = connect(&h, who.token).await;
        let r = call(
            &c,
            "apply_commands",
            json!({"file": file, "idempotencyKey": "mixed",
            "commands": [remove("hero"), frame("other", "Other")]}),
        )
        .await;
        assert_eq!(code_of(&r.body), "forbidden", "{}: {}", who.name, r.body);
        assert_eq!(nodes(&h, &file), Some(2), "{} wrote part of it", who.name);
    }
}

/// A delete of a node that is not in the file asks nobody and keeps the refusal it had, for both kinds.
#[tokio::test]
async fn a_delete_of_a_node_that_is_not_there_is_not_asked_for_either_kind() {
    for who in [&BEA, &ALL] {
        let (h, file) = seeded("f").await;
        let c = connect(&h, who.token).await;
        let r = call(
            &c,
            "apply_commands",
            json!({"file": file, "idempotencyKey": "ghost", "commands": [remove("ghost")]}),
        )
        .await;
        assert!(r.is_error, "{}: {}", who.name, r.body);
        assert_ne!(code_of(&r.body), "approval_required", "{}", who.name);
        assert!(h.spy.server.pending_approvals("ws_1").is_empty());
    }
}

/// A small delete (a leaf) is a Change for everyone with the tier: no approval for a person, an agent or an agent
/// without the Delete tier. This is the rule that was there before; the slice leaves it alone.
#[tokio::test]
async fn a_small_delete_stays_a_change_for_every_kind_that_may_change() {
    for who in [&BEA, &ALL, &EDITOR, &WRITER] {
        let (h, file) = seeded("f").await;
        let c = connect(&h, who.token).await;
        let r = call(
            &c,
            "apply_commands",
            json!({"file": file, "idempotencyKey": "leaf", "commands": [remove("title")]}),
        )
        .await;
        assert!(!r.is_error, "{}: {}", who.name, r.body);
        assert_eq!(nodes(&h, &file), Some(1), "{}", who.name);
        assert!(h.spy.server.pending_approvals("ws_1").is_empty());
    }
}
