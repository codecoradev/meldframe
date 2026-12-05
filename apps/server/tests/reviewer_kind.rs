//! ADR-0022, slice 14: the reviewer check reads the kind of the principal. A person may set a review state and make a
//! checkpoint, an agent never may, whatever tiers it holds and whatever its actor is called. The kind comes from the
//! credential (here an authenticator that answers `Principal::person` or `Principal::agent` for a token), so an agent
//! that borrows the person's actor string is still refused, and `canReview` and `canCreate` of the lists say the same
//! thing as the refusal, down to the app layer that shows or hides the controls.
//!
//! The development-token side of it (which `MELDFRAME_DEV_TOKENS` entries are people) is in `setter.rs`, `probing.rs`
//! and `reviewer_binary.rs`; the table of ADR-0021's actors, judged by kind, is in `setter.rs`.

mod mcp_common;
mod principal_world;

use mcp_common::*;
use meldframe_app::{Action, App, Wire, answers::action_of};
use meldframe_http::live::LiveSource;
use meldframe_principal::Principal;
use meldframe_protocol::ServerMsg;
use meldframe_server::Frame;
use principal_world::*;
use serde_json::{Value, json};

const REVIEW: &str = "/v1/files/f/batches/1/review";
const BATCHES: &str = "/v1/files/f/batches";
const CHECKPOINTS: &str = "/v1/files/f/checkpoints";

/// Every agent of the world, the borrower of the person's actor among them.
fn agents() -> Vec<&'static Who> {
    let mut all: Vec<&Who> = EVERYONE
        .iter()
        .copied()
        .filter(|w| !w.is_person())
        .collect();
    all.push(&IMPOSTOR);
    all
}

/// Batch 1 of `f`, written by an agent with a note, so there is a batch to review.
async fn seed(h: &Harness) {
    let c = connect(h, ALL.token).await;
    let args = json!({"file": "f", "idempotencyKey": "seed", "note": "seed", "commands": [frame("hero", "Hero")]});
    let r = call(&c, "apply_commands", args).await;
    assert!(!r.is_error, "{}", r.body);
}

async fn put(h: &Harness, who: &Who, state: &str) -> (u16, Value) {
    let body = json!({ "state": state });
    rest(h, who, "PUT", REVIEW, Some(body)).await
}

/// The header of batch 1 as the list route says it.
async fn header(h: &Harness) -> Value {
    let (status, list) = rest(h, &BEA, "GET", BATCHES, None).await;
    assert_eq!(status, 200, "{list}");
    list["batches"][0].clone()
}

#[tokio::test]
async fn no_agent_sets_a_review_state_whatever_tiers_it_holds_or_what_it_is_called() {
    let h = world().await;
    seed(&h).await;
    // Every agent of the world, one of them with every tier and one named like the person: refused, for each state.
    for who in agents() {
        for state in ["accepted", "needs_review", "unreviewed"] {
            let (status, body) = put(&h, who, state).await;
            assert_eq!(
                (status, code_of(&body)),
                (403, "forbidden"),
                "{} {state}: {body}",
                who.name
            );
            let said = body["error"]["message"].as_str().unwrap_or("");
            assert!(said.contains("only a person"), "{}: {said}", who.name);
        }
    }
    let h1 = header(&h).await;
    assert_eq!(
        (
            h1["review"].clone(),
            h1["rev"].clone(),
            h1["reviewedBy"].clone()
        ),
        (json!("unreviewed"), json!(1), Value::Null),
        "no refused call wrote anything"
    );
    // The person is let in, on the same route and the same body.
    let (status, body) = put(&h, &BEA, "accepted").await;
    assert_eq!(status, 200, "{body}");
    assert_eq!(body["batch"]["reviewedBy"], "user:bea");
}

#[tokio::test]
async fn an_agent_that_borrows_the_persons_actor_is_judged_by_its_credential() {
    let h = world().await;
    seed(&h).await;
    assert_eq!(IMPOSTOR.actor, BEA.actor, "the two share one actor string");
    // The setter, the list that offers it, the checkpoint create and its list, and the state of a checkpoint.
    let (status, body) = put(&h, &IMPOSTOR, "accepted").await;
    assert_eq!((status, code_of(&body)), (403, "forbidden"), "{body}");
    let create = json!({"key": "k-imp", "kind": "manual", "label": "mine"});
    let (status, body) = rest(&h, &IMPOSTOR, "POST", CHECKPOINTS, Some(create.clone())).await;
    assert_eq!((status, code_of(&body)), (403, "forbidden"), "{body}");
    for (who, offered) in [(&IMPOSTOR, false), (&BEA, true)] {
        let (_, list) = rest(&h, who, "GET", BATCHES, None).await;
        assert_eq!(list["canReview"], offered, "{}: {list}", who.name);
        let (_, list) = rest(&h, who, "GET", CHECKPOINTS, None).await;
        assert_eq!(list["canCreate"], offered, "{}: {list}", who.name);
    }
    assert_eq!(header(&h).await["review"], "unreviewed");
    // The person, with the same actor, may do both, and the borrower still may not read what the person made.
    let (status, made) = rest(&h, &BEA, "POST", CHECKPOINTS, Some(create)).await;
    assert_eq!(status, 200, "{made}");
    let n = made["checkpoint"]["n"].as_u64().unwrap();
    let state = format!("{CHECKPOINTS}/{n}/state");
    let (status, body) = rest(&h, &IMPOSTOR, "GET", &state, None).await;
    assert_eq!((status, code_of(&body)), (403, "forbidden"), "{body}");
    assert_eq!(rest(&h, &BEA, "GET", &state, None).await.0, 200);
}

#[tokio::test]
async fn a_person_sets_flags_and_clears_and_setting_the_same_state_changes_nothing() {
    let h = world().await;
    seed(&h).await;
    let steps = [
        ("accepted", 2, 0),
        ("needs_review", 3, 1),
        ("unreviewed", 4, 1),
    ];
    for (state, rev, count) in steps {
        let (status, body) = put(&h, &BEA, state).await;
        assert_eq!(status, 200, "{state}: {body}");
        let b = &body["batch"];
        assert_eq!(
            (
                b["review"].clone(),
                b["rev"].clone(),
                b["reviewedBy"].clone()
            ),
            (json!(state), json!(rev), json!("user:bea")),
            "{state}"
        );
        assert_eq!(body["unreviewedCount"], count, "{state}");
    }
    // The same state again is a 200 that changes nothing: no new rev, and the row is as it was.
    let (status, again) = put(&h, &BEA, "unreviewed").await;
    assert_eq!(status, 200, "{again}");
    assert_eq!(again["batch"]["rev"], 4);
    assert_eq!(header(&h).await, again["batch"]);
}

#[tokio::test]
async fn a_refused_agent_writes_nothing_and_sends_no_frame_while_a_person_sends_one() {
    let h = world().await;
    seed(&h).await;
    let watcher = Principal::person("ws_1", "user:watcher");
    let id = h.spy.server.subscribe(&watcher, "f", 0, 0).unwrap().id;
    for who in agents() {
        for state in ["accepted", "needs_review"] {
            assert_eq!(put(&h, who, state).await.0, 403, "{}", who.name);
        }
    }
    let batch_frames = |h: &Harness| -> Vec<u64> {
        let all = h.spy.server.poll(&watcher, "f", id, 0, 100_000);
        all.into_iter()
            .filter_map(|f| match f {
                Frame::Ephemeral(ServerMsg::Batch { rev, .. }) => Some(rev),
                _ => None,
            })
            .collect()
    };
    // The seed was written before the stream opened, so a stream that heard nothing heard no review.
    assert!(
        batch_frames(&h).is_empty(),
        "an agent's refusal sent a frame"
    );
    assert_eq!(header(&h).await["rev"], 1);
    assert_eq!(put(&h, &BEA, "accepted").await.0, 200);
    // The idempotent repeat of the person sends nothing more.
    assert_eq!(put(&h, &BEA, "accepted").await.0, 200);
    assert_eq!(
        batch_frames(&h),
        [2],
        "one change by the person; the repeat sent nothing"
    );
}

#[tokio::test]
async fn can_review_reaches_the_app_layer_as_the_server_says_it() {
    let h = world().await;
    seed(&h).await;
    let mut who: Vec<(&Who, bool)> = vec![(&BEA, true)];
    who.extend(agents().into_iter().map(|w| (w, false)));
    for (w, expected) in who {
        let (status, list) = rest(&h, w, "GET", BATCHES, None).await;
        assert_eq!(status, 200, "{}: {list}", w.name);
        let wire = Wire::Batches {
            status,
            body: list.to_string(),
        };
        let Some(action @ Action::BatchesLoaded { .. }) = action_of(wire) else {
            panic!("{}: the list is a page", w.name);
        };
        let mut app = App::new(w.actor, "ed", 1, vec![], 0).unwrap();
        app.dispatch(action);
        let activity = &app.state().activity;
        assert_eq!(activity.can_review, expected, "{}", w.name);
        assert_eq!(activity.rows.len(), 1, "{}", w.name);
    }
}
