//! The link on the live socket (E8.4.2): what the browser half did before the machine moved out of it, read again without a browser.
//! The load first, the socket from the number the file holds, the ops one at a time in order and for the connection they were made
//! for, the ping and the tick, a loss told to the app, and what stops a connection that was asked to go. With `Fallback::OFF` a
//! socket that cannot be had is never replaced by anything.

mod common;

use common::{Rig, op, snapshot};
use meldframe_app_model::state::Connection;
use meldframe_app_model::{Action, Effect};
use meldframe_net_core::link::{Fallback, SocketCmd, SocketEvent, Transport};
use meldframe_net_core::{NoAnswer, Output};

const EVENT: &str = r#"{"type":"event","room":"f","seq":8,"actor":"a","key":"k8","command":{"type":"removeNode","id":"x"}}"#;

fn live_rig() -> Rig {
    let mut rig = Rig::new(Fallback::OFF);
    rig.start(7);
    rig.subscribed(1);
    rig.take_words();
    rig
}

#[test]
fn the_first_cycle_loads_the_file_and_the_socket_opens_after_its_number() {
    let mut rig = Rig::new(Fallback::OFF);
    rig.start(7);
    assert_eq!(rig.paths(), ["/v1/files/f"]);
    assert_eq!(rig.words(), ["ok", "reload 7"]);
    assert_eq!(
        rig.opens(),
        [(1, 7)],
        "a load opens no socket of its own: the Subscribe after it does"
    );
    rig.subscribed(1);
    assert_eq!(rig.words().last().map(String::as_str), Some("connected"));
    assert_eq!(rig.connection, Connection::Live);
}

#[test]
fn a_failed_load_is_a_problem_and_a_lost_connection_and_the_next_subscribe_loads_again() {
    let mut rig = Rig::new(Fallback::OFF);
    rig.answer([Err(NoAnswer)]);
    rig.settle_all();
    assert_eq!(rig.words(), ["server 0", "disconnected"]);
    assert!(rig.opens().is_empty());
    // The app's backoff is over and it subscribes: the half has no file yet, so it loads before it opens anything.
    rig.answer([snapshot(4)]);
    rig.advance(1_000);
    assert_eq!(rig.paths(), ["/v1/files/f", "/v1/files/f"]);
    assert_eq!(rig.opens(), [(1, 4)]);
}

#[test]
fn what_the_socket_says_reaches_the_app_as_the_actions_it_takes() {
    let mut rig = live_rig();
    rig.say(1, SocketEvent::Text(EVENT.into()));
    rig.say(1, SocketEvent::Text(r#"{"type":"heartbeat"}"#.into()));
    rig.say(1, SocketEvent::Text(r#"{"type":"pong"}"#.into()));
    assert_eq!(rig.words(), ["event 8", "heartbeat"]);
    rig.say(1, SocketEvent::Text("not json".into()));
    assert_eq!(rig.words().last().map(String::as_str), Some("disconnected"));
    assert_eq!(rig.closes(), [1]);
}

#[test]
fn a_late_event_of_a_socket_that_is_gone_is_ignored() {
    let mut rig = live_rig();
    rig.effects(vec![Effect::Reconnect { after_ms: 500 }]);
    rig.settle_all();
    assert_eq!(rig.closes(), [1]);
    rig.take_words();
    rig.say(1, SocketEvent::Closed);
    rig.say(1, SocketEvent::Text(EVENT.into()));
    assert!(rig.words().is_empty(), "{:?}", rig.words());
}

#[test]
fn the_app_taking_the_connection_down_closes_the_socket_and_the_reconnect_comes_after_its_wait() {
    let mut rig = live_rig();
    rig.effects(vec![Effect::Reconnect { after_ms: 500 }]);
    rig.settle_all();
    rig.advance(499);
    assert!(!rig.words().contains(&"reconnect".to_string()));
    rig.advance(1);
    assert_eq!(rig.words(), ["reconnect"]);
}

#[test]
fn a_socket_the_browser_would_not_make_is_a_problem_and_a_lost_connection() {
    let mut rig = Rig::new(Fallback::OFF);
    rig.start(7);
    rig.take_words();
    rig.say(1, SocketEvent::Refused);
    assert_eq!(rig.words(), ["server 0", "disconnected"]);
}

#[test]
fn the_socket_is_pinged_every_fifteen_seconds_and_a_ping_the_socket_cannot_take_loses_the_connection()
 {
    let mut rig = live_rig();
    rig.advance(14_999);
    assert!(
        rig.cmds
            .iter()
            .all(|c| !matches!(c, SocketCmd::Send { .. }))
    );
    rig.advance(1);
    let sends: Vec<_> = rig
        .cmds
        .iter()
        .filter_map(|c| match c {
            SocketCmd::Send { id, text } => Some((*id, text.clone())),
            _ => None,
        })
        .collect();
    assert_eq!(sends.len(), 1, "{sends:?}");
    assert_eq!(sends[0].0, 1);
    assert!(sends[0].1.contains(r#""ping""#), "{}", sends[0].1);
    // The browser says the write failed: the connection is lost.
    rig.say(1, SocketEvent::Failed);
    assert_eq!(rig.words().last().map(String::as_str), Some("disconnected"));
}

#[test]
fn the_app_is_told_the_time_every_second() {
    let mut rig = live_rig();
    let ticks = |rig: &Rig| {
        rig.heard
            .iter()
            .filter(|o| matches!(o, Output::Action(Action::Tick { .. })))
            .count()
    };
    let before = ticks(&rig);
    for _ in 0..5 {
        rig.advance(1_000);
    }
    assert_eq!(ticks(&rig) - before, 5);
}

#[test]
fn a_resync_or_a_gap_subscribes_again_on_the_socket_that_is_open() {
    let mut rig = live_rig();
    rig.effects(vec![Effect::Subscribe { after_seq: 3 }]);
    rig.settle_all();
    let text = rig
        .cmds
        .iter()
        .find_map(|c| match c {
            SocketCmd::Send { id: 1, text } => Some(text.clone()),
            _ => None,
        })
        .expect("a subscribe on socket 1");
    let value: serde_json::Value = serde_json::from_str(&text).expect("json");
    assert_eq!(value["type"], "subscribe");
    assert_eq!(value["sinceSeq"], 3);
    assert_eq!(value["room"], "f");
    assert_eq!(rig.opens().len(), 1, "no new socket");
    // A refusal of that subscribe is the app's to read, and only when it answers the one that is out.
    let id = value["id"].as_str().expect("an id").to_string();
    let refused = format!(
        r#"{{"type":"error","id":"{id}","message":"m","retryable":true,"code":"rate_limited"}}"#
    );
    rig.say(1, SocketEvent::Text(refused));
    assert!(
        rig.words().iter().any(|w| w.starts_with("action Wire")),
        "{:?}",
        rig.words()
    );
}

#[test]
fn ops_go_one_at_a_time_in_order() {
    let mut rig = live_rig();
    rig.answer([
        Ok((200, "{}".into())),
        Ok((200, "{}".into())),
        Ok((200, "{}".into())),
    ]);
    rig.effects(vec![Effect::SendOps {
        ops: vec![op("a"), op("b"), op("c")],
    }]);
    rig.settle_all();
    let posts: Vec<_> = rig.fetches.iter().skip(1).collect();
    assert_eq!(posts.len(), 3);
    assert!(
        posts
            .iter()
            .all(|f| f.path == "/v1/files/f/tools/apply_commands")
    );
    let keys: Vec<_> = posts
        .iter()
        .map(|f| f.body.as_deref().unwrap_or_default().to_string())
        .collect();
    assert!(
        keys[0].contains(r#""key":"a""#)
            && keys[1].contains(r#""key":"b""#)
            && keys[2].contains(r#""key":"c""#)
    );
}

#[test]
fn an_op_that_gets_no_answer_ends_the_epoch_and_the_rest_is_not_sent_and_the_app_hears_a_lost_connection()
 {
    let mut rig = live_rig();
    rig.answer([Err(NoAnswer)]);
    rig.effects(vec![Effect::SendOps {
        ops: vec![op("a"), op("b")],
    }]);
    rig.settle_all();
    let posts = rig
        .fetches
        .iter()
        .filter(|f| f.path.ends_with("apply_commands"))
        .count();
    assert_eq!(posts, 1, "b depends on a: it is not sent behind a failure");
    assert_eq!(rig.words(), ["disconnected"]);
    assert_eq!(rig.closes(), [1]);
}

#[test]
fn ops_made_for_a_connection_that_is_gone_are_not_sent() {
    let mut rig = live_rig();
    rig.effects(vec![
        Effect::SendOps { ops: vec![op("a")] },
        Effect::Reconnect { after_ms: 500 },
    ]);
    rig.settle_all();
    assert!(
        rig.fetches
            .iter()
            .all(|f| !f.path.ends_with("apply_commands")),
        "{:?}",
        rig.paths()
    );
}

#[test]
fn a_refused_op_is_handed_to_the_app_with_its_status_and_text() {
    let mut rig = live_rig();
    rig.answer([Ok((422, r#"{"error":{"code":"invalid"}}"#.into()))]);
    rig.effects(vec![Effect::SendOps { ops: vec![op("a")] }]);
    rig.settle_all();
    let refused = rig.heard.iter().any(|o| {
        matches!(
            o,
            Output::Action(Action::Wire {
                wire: meldframe_app_model::wire::Wire::OpRefused { status: 422, key, .. }
            }) if key == "a"
        )
    });
    assert!(refused, "{:?}", rig.words());
    assert_eq!(
        rig.connection,
        Connection::Live,
        "a refusal is not a lost connection"
    );
}

#[test]
fn the_requests_behind_the_other_effects_are_made_and_a_request_with_no_answer_is_the_failure_the_app_reads()
 {
    let mut rig = live_rig();
    rig.effects(vec![Effect::FetchBatches {
        before_n: None,
        after_n: None,
        limit: 20,
    }]);
    rig.settle_all();
    assert_eq!(
        rig.paths().last().map(String::as_str),
        Some("/v1/files/f/batches?limit=20")
    );
    assert!(
        rig.words()
            .iter()
            .any(|w| w.starts_with("action BatchRequestFailed")),
        "{:?}",
        rig.words()
    );
}

#[test]
fn a_halted_app_closes_the_socket_and_drops_what_it_waited_for() {
    let mut rig = live_rig();
    rig.effects(vec![Effect::Reconnect { after_ms: 5_000 }]);
    rig.settle_all();
    rig.app_is(Connection::Halted);
    rig.settle_all();
    rig.take_words();
    rig.advance(6_000);
    assert!(!rig.words().contains(&"reconnect".to_string()));
}

#[test]
fn a_stopped_link_closes_its_socket_and_ends_the_loop() {
    let mut rig = live_rig();
    rig.link.stop();
    assert!(!rig.link.begin_cycle());
    assert_eq!(rig.link.next_fetch(), None);
    assert_eq!(rig.link.settle(), None);
    assert_eq!(rig.link.take_socket_cmds(), [SocketCmd::Close { id: 1 }]);
}

#[test]
fn with_the_fallback_off_a_socket_that_never_comes_up_is_tried_again_and_nothing_polls() {
    let mut rig = Rig::new(Fallback::OFF);
    rig.start(7);
    for round in 1..=8u64 {
        rig.say(round, SocketEvent::Closed);
        rig.advance(1_000);
        assert_eq!(rig.opens().len() as u64, round + 1, "attempt {}", round + 1);
    }
    assert_eq!(rig.link.transport(), Transport::Socket);
    assert!(rig.paths().iter().all(|p| !p.contains("changes")));
}

#[test]
fn an_access_request_is_a_call_and_the_sign_in_is_a_navigation() {
    use meldframe_app_model::AccessRequest;
    let mut rig = live_rig();
    rig.answer([Ok((200, "{}".into()))]);
    rig.effects(vec![Effect::Access {
        request: AccessRequest::FetchGrants {},
    }]);
    rig.settle_all();
    assert!(rig.paths().iter().any(|p| p == "/v1/grants"));
    assert!(
        !rig.link.take_sign_in(),
        "a read of the grants does not leave the page"
    );
    let before = rig.paths().len();
    rig.effects(vec![Effect::Access {
        request: AccessRequest::SignIn {},
    }]);
    rig.cycle();
    assert!(
        rig.link.take_sign_in(),
        "the sign-in asks the driver to navigate"
    );
    assert!(!rig.link.take_sign_in(), "and only once");
    assert_eq!(rig.paths().len(), before, "no request is made for it");
}
