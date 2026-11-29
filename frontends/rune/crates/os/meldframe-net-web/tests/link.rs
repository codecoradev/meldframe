//! The decisions of the browser client, with no browser: what a [`Link`] asks of its glue when the app layer, the network or a
//! timer says something. The same questions the native driver is asked by `meldframe-net`'s tests against the real server.

use meldframe_app_model::state::Connection;
use meldframe_app_model::wire::Wire;
use meldframe_app_model::{Action, Effect, OutOp};
use meldframe_net_core::{Loaded, Output, Problem};
use meldframe_net_web::{Cmd, Later, Link, PROXY_FAILURE_HEADER, answer_of};

fn op(key: &str) -> OutOp {
    OutOp {
        key: key.into(),
        command: serde_json::from_str(r#"{"type":"removeNode","id":"x"}"#).expect("a command"),
        deps: Vec::new(),
    }
}

fn file(seq: u64) -> Loaded {
    Loaded::read(&format!(r#"{{"seq":{seq},"nodes":[]}}"#)).expect("a snapshot")
}

fn actions(cmds: &[Cmd]) -> Vec<&Action> {
    cmds.iter()
        .filter_map(|c| match c {
            Cmd::Out(Output::Action(a)) => Some(a),
            _ => None,
        })
        .collect()
}

fn count(cmds: &[Cmd], what: fn(&Cmd) -> bool) -> usize {
    cmds.iter().filter(|c| what(c)).count()
}

/// A link that loaded `after` and has a socket `1` that is open and subscribed: the app is Live.
fn live(after: u64) -> Link {
    let mut link = Link::new("f");
    link.start();
    link.loaded(Ok(file(after)), 0);
    link.sync(
        vec![Effect::Subscribe { after_seq: after }],
        Connection::Connecting,
    );
    link.opened(1);
    let cmds = link.heard(1, r#"{"type":"subscribed","id":"s1","room":"f"}"#, 5);
    assert!(matches!(
        actions(&cmds)[..],
        [Action::Connected { now_ms: 5 }]
    ));
    link.sync(vec![], Connection::Live);
    link
}

#[test]
fn it_loads_the_file_then_opens_the_socket_after_the_number_the_app_asks_for() {
    let mut link = Link::new("my file");
    let cmds = link.start();
    assert!(matches!(&cmds[..], [Cmd::Load { path }] if path == "/v1/files/my%20file"));
    // Asked again while the load is on its way: no second request.
    assert!(
        link.sync(
            vec![Effect::Subscribe { after_seq: 0 }],
            Connection::Connecting
        )
        .is_empty()
    );
    let cmds = link.loaded(Ok(file(7)), 3);
    assert!(matches!(cmds[0], Cmd::Out(Output::Problem(None))));
    assert!(matches!(
        actions(&cmds)[..],
        [Action::Reload {
            now_ms: 3,
            seq: 7,
            ..
        }]
    ));
    let cmds = link.sync(
        vec![Effect::Subscribe { after_seq: 7 }],
        Connection::Connecting,
    );
    assert!(
        matches!(&cmds[..], [Cmd::OpenSocket { id: 1, path }] if path == "/v1/live/my%20file?after=7")
    );
}

#[test]
fn a_subscribe_before_the_file_is_loaded_loads_it_and_a_failed_load_is_a_problem_and_a_lost_connection()
 {
    let mut link = Link::new("f");
    let cmds = link.sync(
        vec![Effect::Subscribe { after_seq: 0 }],
        Connection::Connecting,
    );
    assert!(matches!(&cmds[..], [Cmd::Load { .. }]));
    let cmds = link.loaded(Err(Problem::Refused { status: 401 }), 1);
    assert!(matches!(
        cmds[0],
        Cmd::Out(Output::Problem(Some(Problem::Refused { status: 401 })))
    ));
    assert!(matches!(actions(&cmds)[..], [Action::Disconnected {}]));
    // The app's backoff asks again: the file is loaded first, not the socket.
    let cmds = link.sync(
        vec![Effect::Subscribe { after_seq: 0 }],
        Connection::Reconnecting { attempt: 1 },
    );
    assert!(matches!(&cmds[..], [Cmd::Load { .. }]));
}

#[test]
fn a_socket_that_closes_is_a_lost_connection_and_the_events_of_an_old_one_are_ignored() {
    let mut link = live(4);
    let cmds = link.closed(1);
    assert_eq!(count(&cmds, |c| matches!(c, Cmd::CloseSocket)), 1);
    assert!(matches!(actions(&cmds)[..], [Action::Disconnected {}]));
    // Nothing more is heard from it, and a second close is not a second loss.
    assert!(link.heard(1, r#"{"type":"heartbeat"}"#, 9).is_empty());
    assert!(link.closed(1).is_empty());
    // The reconnect is the app's: a new socket, the cursor it names.
    let cmds = link.sync(
        vec![Effect::Subscribe { after_seq: 12 }],
        Connection::Reconnecting { attempt: 1 },
    );
    assert!(
        matches!(&cmds[..], [Cmd::OpenSocket { id: 2, path }] if path == "/v1/live/f?after=12")
    );
}

#[test]
fn a_socket_that_never_opened_says_the_server_did_not_answer() {
    let mut link = Link::new("f");
    link.start();
    link.loaded(Ok(file(0)), 0);
    link.sync(
        vec![Effect::Subscribe { after_seq: 0 }],
        Connection::Connecting,
    );
    let cmds = link.closed(1);
    assert!(matches!(
        cmds[0],
        Cmd::Out(Output::Problem(Some(Problem::Server { status: 0 })))
    ));
    assert!(matches!(actions(&cmds)[..], [Action::Disconnected {}]));
}

#[test]
fn a_gap_is_a_subscribe_on_the_same_socket_with_an_id_that_an_error_frame_can_answer() {
    let mut link = live(4);
    let cmds = link.sync(vec![Effect::Subscribe { after_seq: 9 }], Connection::Live);
    let [Cmd::SendText(text)] = &cmds[..] else {
        panic!("one frame, got {cmds:?}");
    };
    let sent: serde_json::Value = serde_json::from_str(text).expect("json");
    assert_eq!(sent["type"], "subscribe");
    assert_eq!(sent["sinceSeq"], 9);
    assert_eq!(sent["id"], "s1");
    let refusal = |id: &str| {
        format!(
            r#"{{"type":"error","id":"{id}","message":"m","retryable":true,"code":"rate_limited"}}"#
        )
    };
    assert!(matches!(
        actions(&link.heard(1, &refusal("s1"), 2))[..],
        [Action::Wire {
            wire: Wire::SubscribeRefused { .. }
        }]
    ));
    assert!(link.heard(1, &refusal("other"), 2).is_empty());
}

#[test]
fn a_frame_that_is_not_the_protocol_loses_the_connection() {
    let mut link = live(0);
    let cmds = link.heard(1, "not json", 1);
    assert_eq!(count(&cmds, |c| matches!(c, Cmd::CloseSocket)), 1);
    assert!(matches!(actions(&cmds)[..], [Action::Disconnected {}]));
}

#[test]
fn ops_go_out_one_at_a_time_in_order_and_a_refusal_goes_to_the_app() {
    let mut link = live(0);
    let cmds = link.sync(
        vec![Effect::SendOps {
            ops: vec![op("a"), op("b"), op("c")],
        }],
        Connection::Live,
    );
    let [
        Cmd::Post {
            key,
            path,
            body,
            epoch,
        },
    ] = &cmds[..]
    else {
        panic!("one request, got {cmds:?}");
    };
    assert_eq!(
        (key.as_str(), path.as_str()),
        ("a", "/v1/files/f/tools/apply_commands")
    );
    assert!(body.contains(r#""key":"a""#));
    let epoch = *epoch;
    // A refusal is the app's to read; the next op goes on.
    let cmds = link.posted(epoch, "a".into(), Ok((422, "{}".into())), 8);
    assert!(matches!(
        actions(&cmds)[..],
        [Action::Wire {
            wire: Wire::OpRefused {
                now_ms: 8,
                status: 422,
                ..
            }
        }]
    ));
    assert!(matches!(&cmds[1], Cmd::Post { key, .. } if key == "b"));
    // An accepted op is confirmed by its event, not by the answer.
    let cmds = link.posted(epoch, "b".into(), Ok((200, String::new())), 8);
    assert!(matches!(&cmds[..], [Cmd::Post { key, .. }] if key == "c"));
    assert!(
        link.posted(epoch, "c".into(), Ok((200, String::new())), 8)
            .is_empty()
    );
}

#[test]
fn a_request_that_gets_no_answer_loses_a_live_connection_and_drops_the_ops_behind_it() {
    let mut link = live(0);
    let cmds = link.sync(
        vec![Effect::SendOps {
            ops: vec![op("a"), op("b")],
        }],
        Connection::Live,
    );
    let Cmd::Post { epoch, .. } = &cmds[0] else {
        panic!("a request");
    };
    let cmds = link.posted(*epoch, "a".into(), Err(()), 1);
    assert_eq!(
        count(&cmds, |c| matches!(c, Cmd::Post { .. })),
        0,
        "b waits for the app"
    );
    assert_eq!(count(&cmds, |c| matches!(c, Cmd::CloseSocket)), 1);
    assert!(matches!(actions(&cmds)[..], [Action::Disconnected {}]));
    // The app sends everything again after it is back, with the same keys: a new epoch, so a new request.
    link.sync(vec![], Connection::Offline);
    let cmds = link.sync(
        vec![Effect::SendOps {
            ops: vec![op("a"), op("b")],
        }],
        Connection::Reconnecting { attempt: 1 },
    );
    let [Cmd::Post { key, epoch, .. }] = &cmds[..] else {
        panic!("one request, got {cmds:?}");
    };
    assert_eq!(key, "a");
    // And in order: `b` goes only after `a` was answered, with the same keys (the server applies a key once).
    let cmds = link.posted(*epoch, "a".into(), Ok((200, String::new())), 2);
    assert!(matches!(&cmds[..], [Cmd::Post { key, .. }] if key == "b"));
}

#[test]
fn an_answer_the_proxy_made_because_the_server_did_not_answer_is_no_answer() {
    // The page's server answers 502 for an upstream that is down, a timeout or a reset socket, and says so in a header: for the
    // link that is a network failure, not a refusal of the op (a refusal is retried by the app and, after three, rolls the edit back).
    for status in [502, 503, 504] {
        assert!(
            answer_of(status, Some("unreachable"), "x".into()).is_err(),
            "{status}"
        );
    }
    assert!(answer_of(200, Some("unreachable"), String::new()).is_err());
    // The same status from the server itself, or a header of another value, is an answer the app layer reads.
    assert_eq!(answer_of(502, None, "b".into()), Ok((502, "b".into())));
    assert_eq!(
        answer_of(503, Some("other"), String::new()),
        Ok((503, String::new()))
    );
    assert_eq!(PROXY_FAILURE_HEADER, "x-meldframe-proxy");
}

#[test]
fn a_file_name_that_is_only_dots_is_never_requested() {
    // The browser reads `/v1/files/..` (and `%2e%2e`) as the parent path, so such a name cannot be addressed: refused at the load.
    for name in [".", "..", "..."] {
        let mut link = Link::new(name);
        let cmds = link.start();
        assert!(
            !cmds.iter().any(|c| matches!(c, Cmd::Load { .. })),
            "{name}"
        );
        assert!(matches!(
            cmds[0],
            Cmd::Out(Output::Problem(Some(Problem::Server { status: 400 })))
        ));
        assert!(matches!(actions(&cmds)[..], [Action::Disconnected {}]));
    }
    assert!(matches!(&Link::new("a.b").start()[..], [Cmd::Load { .. }]));
}

#[test]
fn ops_queued_for_a_connection_that_is_gone_are_not_kept_and_not_sent() {
    let mut link = live(0);
    // 1 is in flight; 2 to 500 wait behind it.
    let ops = (0..500).map(|i| op(&format!("k{i}"))).collect();
    link.sync(vec![Effect::SendOps { ops }], Connection::Live);
    let cmds = link.closed(1);
    assert!(matches!(actions(&cmds)[..], [Action::Disconnected {}]));
    // The request that was in flight answers late: nothing behind it goes out for the old connection.
    let cmds = link.posted(0, "k0".into(), Ok((200, String::new())), 1);
    assert_eq!(count(&cmds, |c| matches!(c, Cmd::Post { .. })), 0);
}

#[test]
fn the_timers_of_the_app_are_the_glues_and_firing_one_is_an_action() {
    let mut link = live(0);
    let cmds = link.sync(
        vec![Effect::Reconnect { after_ms: 2_000 }],
        Connection::Reconnecting { attempt: 1 },
    );
    assert_eq!(count(&cmds, |c| matches!(c, Cmd::CloseSocket)), 1);
    assert!(matches!(
        cmds.last(),
        Some(Cmd::After {
            after_ms: 2_000,
            what: Later::Reconnect
        })
    ));
    assert!(matches!(
        actions(&link.fire(Later::Reconnect, 40))[..],
        [Action::Reconnect { now_ms: 40 }]
    ));
    let cmds = link.sync(vec![Effect::WakeAfter { after_ms: 5 }], Connection::Live);
    assert!(matches!(
        &cmds[..],
        [Cmd::After {
            after_ms: 5,
            what: Later::Tick
        }]
    ));
    assert!(matches!(
        actions(&link.fire(Later::Tick, 41))[..],
        [Action::Tick { now_ms: 41 }]
    ));
}

#[test]
fn a_halted_app_closes_the_socket_and_cancels_the_timers() {
    let mut link = live(0);
    let cmds = link.sync(vec![], Connection::Halted);
    assert_eq!(count(&cmds, |c| matches!(c, Cmd::CloseSocket)), 1);
    assert_eq!(count(&cmds, |c| matches!(c, Cmd::CancelTimers)), 1);
    assert!(link.ping().is_empty());
}

#[test]
fn a_live_connection_the_app_found_silent_is_closed_and_a_ping_is_sent_only_on_an_open_socket() {
    let mut link = Link::new("f");
    link.start();
    link.loaded(Ok(file(0)), 0);
    link.sync(
        vec![Effect::Subscribe { after_seq: 0 }],
        Connection::Connecting,
    );
    assert!(link.ping().is_empty(), "not open yet");
    link.opened(1);
    assert!(matches!(&link.ping()[..], [Cmd::SendText(t)] if t.contains("ping")));
    link.heard(1, r#"{"type":"subscribed","id":"s1","room":"f"}"#, 1);
    link.sync(vec![], Connection::Live);
    let cmds = link.sync(vec![], Connection::Offline);
    assert_eq!(count(&cmds, |c| matches!(c, Cmd::CloseSocket)), 1);
}

#[test]
fn the_other_routes_are_requests_and_a_png_is_nothing() {
    let mut link = live(0);
    let cmds = link.sync(
        vec![
            Effect::FetchCheckpoints {},
            Effect::Render { nodes: vec![] },
        ],
        Connection::Live,
    );
    let [Cmd::Request(call)] = &cmds[..] else {
        panic!("one request, got {cmds:?}");
    };
    assert_eq!(call.path, "/v1/files/f/checkpoints");
}
