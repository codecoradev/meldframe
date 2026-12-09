//! `GET /v1/files/{file}/changes?after=N`: the ops after a number, a page at a time, for a client that cannot keep the live
//! socket open (E8.4.2). The route is a read of the log: the principal and its workspace come from the token, the number is the
//! only state, and what it answers is what the live replay from the same number would have sent.

use axum::{Router, body::Body, http::Request};
use meldframe_host::{Op, Principal};
use meldframe_http::{Authenticator, Config, DevTokens, Rate};
use meldframe_module::{Module, Registrar, RiskTier};
use meldframe_protocol::{ChangesPage, Command};
use meldframe_server::{Frame, Server, SharedServer};
use serde_json::{Value, json};
use std::sync::Arc;
use tower::ServiceExt;

const ALICE: &str = "tok-user-alice-001";
const CAROL: &str = "tok-user-carol-003";

struct Painter;
impl Module for Painter {
    fn name(&self) -> &'static str {
        "painter"
    }
    fn register(&self, r: &mut Registrar) {
        r.agent_tool("paint", "Paint a node.", RiskTier::Change);
    }
}

fn tokens() -> Arc<dyn Authenticator> {
    Arc::new(DevTokens::parse(&format!("{ALICE}:ws_1:user:alice,{CAROL}:ws_2:user:carol")).unwrap())
}

fn config() -> Config {
    let rate = Rate {
        burst: 10_000,
        per_second: 10_000,
    };
    Config {
        per_client: rate,
        per_principal: rate,
        ..Config::default()
    }
}

fn router(server: &Arc<SharedServer>) -> Router {
    let state = meldframe_http::shared(tokens(), server.clone(), config());
    meldframe_http::routes(state.clone())
        .merge(meldframe_http::changes::routes(state, server.clone()))
}

fn who() -> Principal {
    Principal::new("ws_1", "user:alice")
}

fn add(n: u64) -> Op {
    let node = serde_json::from_value(json!({"id": format!("n{n}"), "type": "rect"})).unwrap();
    Op::new(format!("k{n}"), Command::AddNode { node, index: None })
}

/// A server whose file `f` has `count` ops, numbered 1 to `count`, each its own call.
fn server_with(count: u64) -> Server {
    let mut s = Server::assemble_with(vec![Box::new(Painter)]);
    for n in 1..=count {
        s.submit_tool("paint", "f", &who(), vec![add(n)]).unwrap();
    }
    s
}

async fn ask(
    server: &Arc<SharedServer>,
    file: &str,
    query: &str,
    token: Option<&str>,
) -> (u16, Value) {
    let mut r = Request::get(format!("/v1/files/{file}/changes{query}"));
    if let Some(t) = token {
        r = r.header("authorization", format!("Bearer {t}"));
    }
    let res = router(server)
        .oneshot(r.body(Body::empty()).unwrap())
        .await
        .unwrap();
    let status = res.status().as_u16();
    let bytes = axum::body::to_bytes(res.into_body(), 1 << 22)
        .await
        .unwrap();
    (status, serde_json::from_slice(&bytes).unwrap_or_default())
}

async fn page(server: &Arc<SharedServer>, after: u64) -> ChangesPage {
    let (status, v) = ask(server, "f", &format!("?after={after}"), Some(ALICE)).await;
    assert_eq!(status, 200, "{v}");
    serde_json::from_value(v).expect("a page of changes")
}

fn seqs(page: &ChangesPage) -> Vec<u64> {
    page.events.iter().map(|e| e.seq).collect()
}

#[tokio::test]
async fn without_a_valid_token_nothing_is_read() {
    let server = Arc::new(SharedServer::new(server_with(2)));
    for token in [None, Some("nope")] {
        let (status, v) = ask(&server, "f", "?after=0", token).await;
        assert_eq!(
            (status, v["error"]["code"].as_str()),
            (401, Some("unauthenticated"))
        );
    }
}

#[tokio::test]
async fn an_unknown_file_and_another_workspaces_file_are_not_found_and_a_bad_name_is_invalid() {
    let server = Arc::new(SharedServer::new(server_with(2)));
    let (status, v) = ask(&server, "nobody", "?after=0", Some(ALICE)).await;
    assert_eq!(
        (
            status,
            v["error"]["code"].as_str(),
            v["error"]["retryable"].as_bool()
        ),
        (404, Some("not_found"), Some(false))
    );
    // Another workspace has no such file: the same answer as for a name nobody used.
    let (status, v) = ask(&server, "f", "?after=0", Some(CAROL)).await;
    assert_eq!(
        (status, v["error"]["code"].as_str()),
        (404, Some("not_found"))
    );
    let (status, v) = ask(&server, "%2e%2e", "?after=0", Some(ALICE)).await;
    assert_eq!(
        (status, v["error"]["code"].as_str()),
        (400, Some("invalid"))
    );
    // Reading wrote nothing: the file still does not exist.
    assert_eq!(ask(&server, "nobody", "?after=0", Some(ALICE)).await.0, 404);
}

#[tokio::test]
async fn the_query_is_exactly_the_number() {
    let server = Arc::new(SharedServer::new(server_with(2)));
    for query in [
        "",
        "?",
        "?after=",
        "?after=-1",
        "?after=1.5",
        "?after=abc",
        "?after=01",
        "?after=18446744073709551616",
        "?after=1&after=2",
        "?after=1&limit=3",
        "?limit=3&after=1",
        "?since=1",
    ] {
        let (status, v) = ask(&server, "f", query, Some(ALICE)).await;
        assert_eq!(
            (status, v["error"]["code"].as_str()),
            (400, Some("invalid")),
            "{query}"
        );
    }
    // The control: the same file with a good number answers.
    assert_eq!(ask(&server, "f", "?after=0", Some(ALICE)).await.0, 200);
}

#[tokio::test]
async fn a_page_holds_the_ops_after_the_number_in_order_as_the_live_event_frame_has_them() {
    let server = Arc::new(SharedServer::new(server_with(3)));
    let all = page(&server, 0).await;
    assert_eq!(
        (all.seq, seqs(&all), all.more, all.resync),
        (3, vec![1, 2, 3], false, None)
    );
    let first = &all.events[0];
    assert_eq!(
        (first.actor.as_str(), first.key.as_str()),
        ("user:alice", "k1")
    );
    assert!(matches!(first.command, Command::AddNode { .. }));
    // From the middle: only what is after the number, so a client that applied 2 asks for 2 and gets 3.
    assert_eq!(seqs(&page(&server, 2).await), vec![3]);
    // At the head: nothing, and nothing is said about a marker.
    let head = page(&server, 3).await;
    assert_eq!(
        (head.seq, seqs(&head), head.more, head.resync),
        (3, vec![], false, None)
    );
}

#[tokio::test]
async fn a_long_log_comes_in_pages_and_the_number_walks_it_once() {
    let count = 300;
    let server = Arc::new(SharedServer::new(server_with(count)));
    let first = page(&server, 0).await;
    assert_eq!(first.events.len(), meldframe_http::changes::PAGE);
    assert!(first.more, "the page stops before the head");
    assert_eq!(first.seq, count);
    let (mut after, mut walked, mut calls) = (0, Vec::new(), 0);
    loop {
        let p = page(&server, after).await;
        calls += 1;
        walked.extend(seqs(&p));
        after = p.events.last().map_or(after, |e| e.seq);
        if !p.more {
            break;
        }
    }
    assert_eq!(walked, (1..=count).collect::<Vec<_>>());
    assert_eq!(calls, 2);
    // A page that ends exactly at the head does not say `more`.
    let exact = page(&server, count - meldframe_http::changes::PAGE as u64).await;
    assert_eq!(
        (exact.events.len(), exact.more),
        (meldframe_http::changes::PAGE, false)
    );
}

#[tokio::test]
async fn a_number_ahead_of_the_file_gets_the_marker_the_live_socket_sends_and_no_op() {
    let server = Arc::new(SharedServer::new(server_with(3)));
    let ahead = page(&server, 9).await;
    assert_eq!(seqs(&ahead), Vec::<u64>::new());
    assert_eq!(ahead.seq, 3);
    let marker = ahead.resync.expect("a marker");
    assert_eq!((marker.after_seq, marker.latest_seq), (3, 3));
    // The number is read as a number: the largest one is ahead too, not clamped into range.
    let (status, v) = ask(&server, "f", "?after=18446744073709551615", Some(ALICE)).await;
    assert_eq!(status, 200, "{v}");
    assert_eq!(v["resync"]["afterSeq"], 3);
}

#[tokio::test]
async fn it_answers_what_the_live_replay_from_the_same_number_sends() {
    // The live side: a subscription from `after` is the store's range and the window's frames; the polling side must hold the
    // same ops with the same numbers, actors and keys, or a client that switches between the two reads two histories.
    let mut s = server_with(40);
    let live = |s: &mut Server, after: u64| -> Vec<(u64, String, String)> {
        let sub = s.subscribe(&who(), "f", after, 0).unwrap();
        let mut out: Vec<_> = sub
            .replay
            .iter()
            .map(|o| (o.seq, o.actor.clone(), o.key.clone()))
            .collect();
        while let Some(frame) = s.poll(&who(), "f", sub.id, 0) {
            if let Frame::Durable { seq, data } = frame {
                out.push((seq, data.actor, data.key));
            }
        }
        s.unsubscribe(&who(), "f", sub.id);
        out
    };
    let expected: Vec<_> = [0, 1, 17, 39, 40]
        .into_iter()
        .map(|after| (after, live(&mut s, after)))
        .collect();
    let server = Arc::new(SharedServer::new(s));
    for (after, want) in expected {
        let got: Vec<_> = page(&server, after)
            .await
            .events
            .into_iter()
            .map(|e| (e.seq, e.actor, e.key))
            .collect();
        assert_eq!(got, want, "from {after}");
        assert_eq!(got.len() as u64, 40 - after);
    }
}

#[tokio::test]
async fn only_a_read_is_a_route() {
    let server = Arc::new(SharedServer::new(server_with(1)));
    let req = Request::post("/v1/files/f/changes?after=0")
        .header("authorization", format!("Bearer {ALICE}"))
        .header("content-type", "application/json")
        .body(Body::from("{}"))
        .unwrap();
    let res = router(&server).oneshot(req).await.unwrap();
    assert_eq!(res.status().as_u16(), 405);
}

#[tokio::test]
async fn an_answer_is_never_kept_by_a_cache() {
    let server = Arc::new(SharedServer::new(server_with(2)));
    for file in ["f", "nobody"] {
        let req = Request::get(format!("/v1/files/{file}/changes?after=0"))
            .header("authorization", format!("Bearer {ALICE}"))
            .body(Body::empty())
            .unwrap();
        let res = router(&server).oneshot(req).await.unwrap();
        let cache = res
            .headers()
            .get("cache-control")
            .and_then(|v| v.to_str().ok());
        assert_eq!(cache, Some("no-store"), "{file}: {}", res.status());
    }
}

fn is_open(server: &Arc<SharedServer>, workspace: &str, file: &str) -> bool {
    server.with_server(|s| s.with_room(workspace, file, |_| ()).is_some())
}

#[tokio::test]
async fn a_poll_of_a_closed_file_opens_no_room_and_an_open_one_is_left_as_it_was() {
    let mut s = server_with(3);
    assert!(s.close("ws_1", "f"), "the file was open after its writes");
    let server = Arc::new(SharedServer::new(s));
    assert!(!is_open(&server, "ws_1", "f"));
    let got = page(&server, 0).await;
    assert_eq!((seqs(&got), got.seq), (vec![1, 2, 3], 3));
    assert!(
        !is_open(&server, "ws_1", "f"),
        "a read of the log restores no snapshot, replays no op and takes no room slot"
    );
    // A file that is open is read as well, and stays open.
    let s = server_with(2);
    assert!(s.with_room("ws_1", "f", |_| ()).is_some());
    let server = Arc::new(SharedServer::new(s));
    assert_eq!(seqs(&page(&server, 1).await), vec![2]);
    assert!(is_open(&server, "ws_1", "f"));
}

#[tokio::test]
async fn a_workspace_at_its_room_limit_still_polls_a_file_that_is_closed() {
    let mut s = Server::assemble_with(vec![Box::new(Painter)]).with_workspace_rooms(1);
    s.submit_tool("paint", "f", &who(), vec![add(1), add(2)])
        .unwrap();
    s.close("ws_1", "f");
    // The one room the workspace may hold is taken by another file.
    s.submit_tool("paint", "g", &who(), vec![add(1)]).unwrap();
    assert!(
        s.open("ws_1", "f").is_err(),
        "the control: opening the file is refused now"
    );
    let server = Arc::new(SharedServer::new(s));
    let got = page(&server, 0).await;
    assert_eq!(seqs(&got), vec![1, 2], "the poll is not a refused open");
    assert!(!is_open(&server, "ws_1", "f"));
}

#[tokio::test]
async fn a_number_above_nothing_in_an_empty_or_unknown_file_is_the_marker_and_nothing_is_written() {
    let server = Arc::new(SharedServer::new(server_with(2)));
    // A page that held number 4 against a file that has no ops (it was emptied or restored from before) resyncs, and does not
    // stay connected to a file it cannot hear from until the head reaches 4.
    let (status, v) = ask(&server, "nobody", "?after=4", Some(ALICE)).await;
    assert_eq!(status, 200, "{v}");
    assert_eq!(v["seq"].as_u64(), Some(0));
    assert_eq!(v["events"].as_array().map(Vec::len), Some(0));
    assert_eq!(v["resync"]["afterSeq"].as_u64(), Some(0));
    assert_eq!(v["resync"]["latestSeq"].as_u64(), Some(0));
    // Number 0 is the one a page that holds nothing asks with: the file does not exist.
    assert_eq!(ask(&server, "nobody", "?after=0", Some(ALICE)).await.0, 404);
    // Another workspace's file of that name has no ops either, so it answers the same.
    let (status, v) = ask(&server, "f", "?after=4", Some(CAROL)).await;
    assert_eq!(status, 200, "{v}");
    assert_eq!(v["resync"]["latestSeq"].as_u64(), Some(0));
    assert!(!is_open(&server, "ws_1", "nobody"));
}

#[tokio::test]
async fn a_file_of_the_same_name_in_another_workspace_is_a_different_log() {
    let mut s = server_with(2);
    let carol = Principal::new("ws_2", "user:carol");
    s.submit_tool("paint", "f", &carol, vec![add(50), add(51), add(52)])
        .unwrap();
    let server = Arc::new(SharedServer::new(s));
    let mine = page(&server, 0).await;
    assert_eq!((seqs(&mine), mine.seq), (vec![1, 2], 2));
    assert!(mine.events.iter().all(|e| e.actor == "user:alice"));
    let (status, v) = ask(&server, "f", "?after=0", Some(CAROL)).await;
    assert_eq!(status, 200, "{v}");
    let hers: ChangesPage = serde_json::from_value(v).unwrap();
    assert_eq!((seqs(&hers), hers.seq), (vec![1, 2, 3], 3));
    assert!(hers.events.iter().all(|e| e.actor == "user:carol"));
    let ids: Vec<String> = hers
        .events
        .iter()
        .map(|e| match &e.command {
            Command::AddNode { node, .. } => node.id.clone(),
            other => panic!("{other:?}"),
        })
        .collect();
    assert_eq!(ids, ["n50", "n51", "n52"], "only her own ops");
}

#[tokio::test]
async fn a_poll_spends_the_budget_of_the_address() {
    let server = Arc::new(SharedServer::new(server_with(1)));
    let limited = Config {
        per_client: Rate {
            burst: 2,
            per_second: 1,
        },
        ..config()
    };
    let state = meldframe_http::shared(tokens(), server.clone(), limited);
    let app = meldframe_http::routes(state.clone())
        .merge(meldframe_http::changes::routes(state, server.clone()));
    let mut seen = Vec::new();
    for _ in 0..4 {
        let req = Request::get("/v1/files/f/changes?after=0")
            .header("authorization", format!("Bearer {ALICE}"))
            .body(Body::empty())
            .unwrap();
        let res = app.clone().oneshot(req).await.unwrap();
        let status = res.status().as_u16();
        let bytes = axum::body::to_bytes(res.into_body(), 1 << 20)
            .await
            .unwrap();
        let body: Value = serde_json::from_slice(&bytes).unwrap_or_default();
        seen.push((status, body));
    }
    assert_eq!(seen[0].0, 200, "{seen:?}");
    let refused = seen
        .iter()
        .find(|r| r.0 == 429)
        .expect("the budget ran out");
    assert_eq!(refused.1["error"]["code"], "rate_limited");
}
