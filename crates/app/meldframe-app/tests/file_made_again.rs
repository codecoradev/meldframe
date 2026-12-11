//! A file that is deleted and made again under the same name counts from above its old head (ADR-0029), so a client that
//! holds a number of the old file is answered with a marker at the floor, and asking again from its own number would be
//! answered with the same marker for ever. The app starts again as the new, empty file at the floor, and the markers that
//! follow each other with no op applied between them are bounded, so no marker can become a hot loop.

// Under WASM these tests run through wasm-bindgen-test (`just wasm-test`), from the same source as the native run.
#[cfg(target_arch = "wasm32")]
use wasm_bindgen_test::wasm_bindgen_test as test;

use meldframe_app::{Action, App, Connection, Effect, Event, Frame};
use meldframe_protocol::Command;

mod common;
use common::{doc, node};

const T0: u64 = 1_000;

/// An app that is live on the socket over the small file, at number `seq` (the old file's head).
fn live_at(seq: u64) -> App {
    let mut app = App::new("user:me", "c0", 1, doc(), seq).unwrap();
    app.dispatch(Action::Start { now_ms: T0 });
    app.dispatch(Action::Connected { now_ms: T0 });
    assert_eq!(app.state().connection, Connection::Live);
    app.take_events();
    app
}

fn marker(app: &mut App, after_seq: u64, latest_seq: u64) -> Vec<Effect> {
    app.dispatch(Action::Frame {
        now_ms: T0 + 10,
        frame: Frame::Resync {
            after_seq,
            latest_seq,
        },
    })
}

fn added(app: &mut App, seq: u64, id: &str) -> Vec<Effect> {
    app.dispatch(Action::Frame {
        now_ms: T0 + 20,
        frame: Frame::Event {
            seq,
            actor: "agent:b".into(),
            key: Some(format!("k{seq}")),
            command: Command::AddNode {
                node: node(id, "frame", None),
                index: None,
            },
        },
    })
}

fn subscribes(fx: &[Effect]) -> Vec<u64> {
    fx.iter()
        .filter_map(|e| match e {
            Effect::Subscribe { after_seq } => Some(*after_seq),
            _ => None,
        })
        .collect()
}

fn reconnects(fx: &[Effect]) -> Vec<u64> {
    fx.iter()
        .filter_map(|e| match e {
            Effect::Reconnect { after_ms } => Some(*after_ms),
            _ => None,
        })
        .collect()
}

fn ids(app: &App) -> Vec<String> {
    let mut v: Vec<String> = app.nodes().iter().map(|n| n.id.clone()).collect();
    v.sort();
    v
}

#[test]
fn a_marker_above_the_replica_that_answers_a_subscribe_from_its_number_starts_the_new_file_at_the_marker()
 {
    // The old file's head was 3; it was deleted, and the new file has ops 5 and 6 (the floor is 4).
    let mut app = live_at(3);
    let fx = marker(&mut app, 4, 6);
    assert_eq!(subscribes(&fx), [4], "it asks from the floor, once");
    assert!(
        fx.iter().any(|e| matches!(e, Effect::Render { .. })),
        "the old file's nodes leave the screen"
    );
    assert!(app.nodes().is_empty(), "{:?}", ids(&app));
    assert_eq!(app.state().confirmed_seq, 4);
    assert_eq!(app.state().connection, Connection::Live);
    // The replay of the new file continues the number: no gap, no second marker.
    assert!(subscribes(&added(&mut app, 5, "n1")).is_empty());
    assert!(subscribes(&added(&mut app, 6, "n2")).is_empty());
    assert_eq!(ids(&app), ["n1", "n2"]);
    assert_eq!(app.state().confirmed_seq, 6);
    assert_eq!(app.state().connection, Connection::Live);
}

#[test]
fn what_the_person_did_in_the_old_file_is_dropped_and_said() {
    let mut app = live_at(3);
    let fx = app.dispatch(Action::Move {
        id: "r1".into(),
        x: 40.0,
        y: 0.0,
    });
    assert!(
        fx.iter().any(|e| matches!(e, Effect::SendOps { .. })),
        "the edit was sent to the old file"
    );
    assert_eq!(app.state().pending.len(), 1);
    app.take_events();
    let fx = marker(&mut app, 4, 6);
    assert!(app.state().pending.is_empty());
    assert!(
        !fx.iter().any(|e| matches!(e, Effect::SendOps { .. })),
        "an edit of a file that is gone is not sent to the new one"
    );
    let events = app.take_events();
    assert!(
        events
            .iter()
            .any(|e| matches!(e, Event::OpsDropped { count: 1 })),
        "{events:?}"
    );
}

#[test]
fn a_client_that_loaded_a_deleted_name_at_0_recovers_when_the_first_op_of_the_new_file_leaves_a_gap()
 {
    // The shell read a 404 and gave the app an empty file at 0; the file was made after that and its first op is 5.
    let mut app = App::new("user:me", "c0", 1, Vec::new(), 0).unwrap();
    app.dispatch(Action::Start { now_ms: T0 });
    app.dispatch(Action::Connected { now_ms: T0 });
    let mut asked = vec![];
    asked.extend(subscribes(&added(&mut app, 5, "n1")));
    assert_eq!(asked, [0], "the gap asks again from what it has");
    asked.extend(subscribes(&marker(&mut app, 4, 6)));
    assert_eq!(asked, [0, 4], "the marker is answered once, from the floor");
    asked.extend(subscribes(&added(&mut app, 5, "n1")));
    asked.extend(subscribes(&added(&mut app, 6, "n2")));
    assert_eq!(asked, [0, 4], "no loop");
    assert_eq!(ids(&app), ["n1", "n2"]);
    assert_eq!(app.state().confirmed_seq, 6);
}

#[test]
fn a_marker_above_the_replica_is_first_answered_from_the_replica_and_only_then_taken_for_a_new_file()
 {
    let mut app = live_at(0);
    added(&mut app, 1, "n1");
    added(&mut app, 2, "n2");
    // A marker that does not answer a subscribe from the replica's number may be a stale one: it must not skip ops.
    assert_eq!(subscribes(&marker(&mut app, 4, 9)), [2]);
    assert_eq!(app.state().confirmed_seq, 2);
    assert_eq!(ids(&app).len(), 2 + 3, "nothing was thrown away yet");
    // The server could not serve even that: the number is not one of its file.
    assert_eq!(subscribes(&marker(&mut app, 4, 9)), [4]);
    assert_eq!(app.state().confirmed_seq, 4);
    assert!(app.nodes().is_empty());
}

#[test]
fn a_marker_that_names_a_number_past_the_newest_is_not_believed() {
    let mut app = live_at(3);
    let fx = marker(&mut app, 12, 6);
    assert_eq!(subscribes(&fx), [3], "asked from its own number, no reset");
    assert_eq!(app.state().confirmed_seq, 3);
    assert_eq!(ids(&app).len(), 3);
}

#[test]
fn markers_one_after_the_other_with_no_op_applied_end_in_a_lost_connection_that_waits() {
    let mut app = live_at(5);
    let mut asked = 0;
    // A server that answers every subscribe with a marker at the number the app holds: nothing to reset, nothing to apply.
    for _ in 0..4 {
        asked += subscribes(&marker(&mut app, 5, 9)).len();
    }
    assert_eq!(asked, 4);
    assert_eq!(app.state().connection, Connection::Live);
    let fx = marker(&mut app, 5, 9);
    assert!(
        subscribes(&fx).is_empty(),
        "the fifth is not answered at once"
    );
    assert_eq!(app.state().connection, Connection::Offline);
    let wait = reconnects(&fx);
    assert_eq!(wait.len(), 1);
    assert!((500..=1_000).contains(&wait[0]), "{wait:?}");
    // The attempt that follows is allowed its own run, and the next loss waits longer.
    app.dispatch(Action::Reconnect { now_ms: T0 + 2_000 });
    app.dispatch(Action::Connected { now_ms: T0 + 2_010 });
    for _ in 0..4 {
        marker(&mut app, 5, 9);
    }
    assert_eq!(app.state().connection, Connection::Live);
    let wait = reconnects(&marker(&mut app, 5, 9));
    assert_eq!(wait.len(), 1);
    assert!((1_000..=2_000).contains(&wait[0]), "{wait:?}");
}

#[test]
fn an_op_applied_between_markers_starts_the_count_again() {
    let mut app = live_at(5);
    for round in 0..3u64 {
        for _ in 0..3 {
            assert_eq!(subscribes(&marker(&mut app, 5 + round, 20)).len(), 1);
        }
        added(&mut app, 6 + round, &format!("n{round}"));
    }
    assert_eq!(app.state().connection, Connection::Live);
}

#[test]
fn a_server_that_answers_every_subscribe_with_a_newer_marker_restarts_the_file_a_bounded_number_of_times()
 {
    let mut app = live_at(5);
    // The server's answer to each subscribe is a marker one above what was asked: every one looks like a newer file.
    let (mut sent, mut restarts, mut waited) = (0usize, 0usize, false);
    let mut fx = marker(&mut app, 6, 6);
    for _ in 0..50 {
        if !reconnects(&fx).is_empty() {
            waited = true;
            break;
        }
        let next = subscribes(&fx);
        assert!(next.len() <= 1, "{next:?}");
        match next.first() {
            Some(&after) => {
                sent += 1;
                fx = marker(&mut app, after + 1, after + 1);
            }
            None => break,
        }
        restarts += 1;
    }
    assert!(waited, "the loop ended in the backoff: {sent} subscribes");
    assert_eq!(app.state().connection, Connection::Offline);
    assert!(
        sent <= 4 && restarts <= 4,
        "{sent} subscribes, {restarts} restarts: bounded by MAX_MARKERS"
    );
}
