//! The polling fallback of the link (E8.4.2, box 1): when it starts, what it asks, what the app hears, and how it fails. The probe
//! that takes the socket back is in `link_probe.rs`.

mod common;

use common::{Rig, changes, op, snapshot};
use meldframe_app_model::Effect;
use meldframe_app_model::state::Connection;
use meldframe_net_core::link::{Fallback, SocketEvent, Transport};
use meldframe_net_core::link::{OP_POLL_MS, POLL_MS, POLLS_PER_CYCLE};
use meldframe_net_core::{Method, NoAnswer};

/// A rig on `Fallback::AFTER_THREE` whose socket was closed by the network three times in a row, so the next attempt polls. The
/// answers it has queued are for the polls that follow.
pub fn refused_three_times() -> Rig {
    let mut rig = Rig::new(Fallback::AFTER_THREE);
    rig.start(7);
    for attempt in 1..=3u64 {
        rig.say(attempt, SocketEvent::Closed);
        if attempt < 3 {
            rig.advance(common::BACKOFF_MS);
        }
    }
    assert_eq!(rig.link.transport(), Transport::Poll);
    rig
}

fn quiet(seq: u64, n: usize) -> Vec<common::Reply> {
    (0..n).map(|_| changes(seq, &[], false)).collect()
}

#[test]
fn the_third_attempt_that_never_subscribes_makes_the_next_one_a_poll() {
    let mut rig = refused_three_times();
    assert_eq!(rig.opens().len(), 3);
    rig.answer([changes(8, &[8], false)]);
    rig.advance(common::BACKOFF_MS);
    assert_eq!(rig.opens().len(), 3, "no fourth socket");
    let poll = rig.fetches.last().expect("a poll").clone();
    assert_eq!(
        (poll.method, poll.path.as_str(), poll.body),
        (Method::Get, "/v1/files/f/changes?after=7", None)
    );
    let words = rig.words();
    assert_eq!(
        &words[words.len() - 3..],
        ["ok", "connected", "event 8"],
        "{words:?}"
    );
    assert_eq!(rig.connection, Connection::Live);
}

#[test]
fn two_failures_do_not_poll_and_a_subscribed_socket_starts_the_count_again() {
    let mut rig = Rig::new(Fallback::AFTER_THREE);
    rig.start(7);
    rig.say(1, SocketEvent::Closed);
    rig.advance(common::BACKOFF_MS);
    rig.say(2, SocketEvent::Closed);
    rig.advance(common::BACKOFF_MS);
    assert_eq!(rig.link.transport(), Transport::Socket);
    rig.subscribed(3);
    // A socket that was subscribed and then lost is no failed attempt.
    rig.say(3, SocketEvent::Closed);
    for attempt in 4..=5u64 {
        rig.advance(common::BACKOFF_MS);
        rig.say(attempt, SocketEvent::Closed);
    }
    assert_eq!(
        rig.link.transport(),
        Transport::Socket,
        "two in a row again, not three"
    );
    assert!(rig.paths().iter().all(|p| !p.contains("changes")));
}

#[test]
fn an_attempt_the_app_gives_up_with_no_word_from_the_socket_counts_as_failed() {
    // A proxy that holds the upgrade open and never answers: the app ends the attempt after its 10 seconds and asks for a reconnect.
    let mut rig = Rig::new(Fallback::AFTER_THREE);
    rig.start(7);
    for _ in 0..3 {
        rig.effects(vec![
            Effect::Reconnect { after_ms: 1 },
            Effect::Subscribe { after_seq: 7 },
        ]);
        rig.settle_all();
    }
    assert_eq!(rig.link.transport(), Transport::Poll);
    assert_eq!(rig.opens().len(), 3);
    assert!(
        rig.paths()
            .last()
            .is_some_and(|p| p.contains("changes?after=7")),
        "{:?}",
        rig.paths()
    );
}

#[test]
fn a_link_that_may_not_poll_never_does() {
    let mut rig = Rig::new(Fallback::OFF);
    rig.start(7);
    for attempt in 1..=6u64 {
        rig.say(attempt, SocketEvent::Closed);
        rig.advance(common::BACKOFF_MS);
    }
    assert_eq!(rig.link.transport(), Transport::Socket);
    assert!(rig.paths().iter().all(|p| !p.contains("changes")));
}

#[test]
fn a_link_told_the_network_refuses_the_socket_polls_from_the_first_subscribe() {
    let mut rig = Rig::new(Fallback::FROM_THE_START);
    assert_eq!(rig.link.transport(), Transport::Poll);
    rig.answer([snapshot(7), changes(7, &[], false)]);
    rig.settle_all();
    assert!(rig.opens().is_empty());
    assert_eq!(rig.paths(), ["/v1/files/f", "/v1/files/f/changes?after=7"]);
    assert_eq!(
        rig.words(),
        ["ok", "reload 7", "ok", "connected", "heartbeat"]
    );
}

#[test]
fn the_number_is_the_last_op_fed_and_a_page_that_says_more_is_asked_for_again_at_once() {
    let mut rig = refused_three_times();
    rig.answer([changes(10, &[8, 9], true), changes(10, &[10], false)]);
    rig.answer(quiet(10, 5));
    rig.advance(common::BACKOFF_MS);
    let paths = rig.paths();
    let polls: Vec<_> = paths.iter().filter(|p| p.contains("changes")).collect();
    assert_eq!(
        polls,
        ["/v1/files/f/changes?after=7", "/v1/files/f/changes?after=9"]
    );
    assert_eq!(rig.seq, 10);
    // Then it waits: the next poll is two seconds after the last answer, from the last op.
    rig.advance(POLL_MS - 1);
    assert_eq!(
        rig.paths().iter().filter(|p| p.contains("changes")).count(),
        2
    );
    rig.advance(1);
    assert_eq!(
        rig.paths().last().map(String::as_str),
        Some("/v1/files/f/changes?after=10")
    );
}

#[test]
fn a_page_that_says_more_and_holds_nothing_new_does_not_spin() {
    let mut rig = refused_three_times();
    rig.answer(std::iter::repeat_with(|| changes(9, &[], true)).take(20));
    rig.advance(common::BACKOFF_MS);
    let polls = rig.paths().iter().filter(|p| p.contains("changes")).count();
    assert_eq!(
        polls, 1,
        "a server that says more and sends nothing is asked again in two seconds, not at once"
    );
}

#[test]
fn an_answer_with_no_op_is_a_heartbeat_and_one_with_ops_is_not() {
    let mut rig = refused_three_times();
    rig.answer([changes(7, &[], false), changes(8, &[8], false)]);
    rig.advance(common::BACKOFF_MS);
    rig.take_words();
    rig.advance(POLL_MS);
    let words = rig.take_words();
    assert!(words.contains(&"event 8".to_string()));
    assert!(!words.contains(&"heartbeat".to_string()), "{words:?}");
    rig.answer([changes(8, &[], false)]);
    rig.advance(POLL_MS);
    assert_eq!(rig.take_words(), ["heartbeat"]);
}

#[test]
fn an_op_the_server_accepted_brings_the_next_poll_soon() {
    let mut rig = refused_three_times();
    rig.answer([changes(7, &[], false)]);
    rig.advance(common::BACKOFF_MS);
    let before = rig.fetches.len();
    rig.answer([Ok((200, "{}".into())), changes(8, &[8], false)]);
    rig.effects(vec![Effect::SendOps {
        ops: vec![op("k8")],
    }]);
    rig.settle_all();
    assert_eq!(rig.fetches.len(), before + 1, "the op itself");
    rig.advance(OP_POLL_MS - 1);
    assert_eq!(rig.fetches.len(), before + 1);
    rig.advance(1);
    assert_eq!(rig.fetches.len(), before + 2);
    assert!(rig.words().contains(&"event 8".to_string()));
}

#[test]
fn a_failed_poll_is_a_lost_connection_and_the_next_subscribe_asks_from_the_number_the_app_holds() {
    let mut rig = refused_three_times();
    rig.answer([changes(9, &[8, 9], false)]);
    rig.advance(common::BACKOFF_MS);
    rig.take_words();
    // The next poll gets no answer.
    rig.answer([Err(NoAnswer)]);
    rig.advance(POLL_MS);
    assert_eq!(rig.take_words(), ["server 0", "disconnected"]);
    let polls = rig.paths().iter().filter(|p| p.contains("changes")).count();
    // Nothing polls while the app waits out its backoff.
    rig.advance(common::BACKOFF_MS - 1);
    assert_eq!(
        rig.paths().iter().filter(|p| p.contains("changes")).count(),
        polls
    );
    rig.answer([changes(9, &[], false)]);
    rig.advance(1);
    assert_eq!(
        rig.paths().last().map(String::as_str),
        Some("/v1/files/f/changes?after=9")
    );
    assert_eq!(
        rig.take_words().first().map(String::as_str),
        Some("reconnect")
    );
    assert_eq!(rig.connection, Connection::Live);
}

#[test]
fn a_refusal_of_the_token_is_said_as_the_status_and_a_gateway_page_is_a_lost_connection() {
    let mut rig = refused_three_times();
    rig.answer([Ok((401, "{}".into()))]);
    rig.advance(common::BACKOFF_MS);
    assert_eq!(
        &rig.words()[rig.words().len() - 2..],
        ["refused 401", "disconnected"]
    );
    rig.take_words();
    rig.advance(common::BACKOFF_MS);
    rig.answer([Ok((503, "<h1>x</h1>".into()))]);
    rig.advance(common::BACKOFF_MS);
    // The 503 of a gateway is not the server's: the link reads it as the status it is and loses the connection.
    assert!(
        rig.words().iter().any(|w| w == "server 503"),
        "{:?}",
        rig.words()
    );
}

#[test]
fn a_file_the_server_does_not_know_is_a_quiet_one_and_a_missing_route_is_not() {
    let mut rig = refused_three_times();
    let own = r#"{"error":{"code":"not_found","message":"m","retryable":false}}"#;
    rig.answer([Ok((404, own.into()))]);
    rig.advance(common::BACKOFF_MS);
    assert_eq!(
        &rig.words()[rig.words().len() - 3..],
        ["ok", "connected", "heartbeat"]
    );
    let mut rig = refused_three_times();
    rig.answer([Ok((404, String::new()))]);
    rig.advance(common::BACKOFF_MS);
    assert_eq!(
        &rig.words()[rig.words().len() - 2..],
        ["server 404", "disconnected"]
    );
}

#[test]
fn an_op_at_or_below_the_number_the_app_holds_is_not_fed_again() {
    let mut rig = refused_three_times();
    rig.answer([changes(9, &[5, 7, 8, 9], false)]);
    rig.advance(common::BACKOFF_MS);
    let words = rig.words();
    assert_eq!(
        &words[words.len() - 2..],
        ["event 8", "event 9"],
        "{words:?}"
    );
}

#[test]
fn a_marker_sends_the_app_back_to_a_number_and_the_next_poll_asks_from_it() {
    let mut rig = refused_three_times();
    rig.answer([changes(9, &[8, 9], false)]);
    rig.advance(common::BACKOFF_MS);
    // The server says the app is ahead of it: the app subscribes from the marker's number (the fake app does what the real one does).
    let marker = r#"{"seq":3,"events":[],"resync":{"afterSeq":3,"latestSeq":3}}"#;
    rig.answer([Ok((200, marker.into())), changes(3, &[], false)]);
    rig.advance(POLL_MS);
    assert_eq!(
        rig.paths().last().map(String::as_str),
        Some("/v1/files/f/changes?after=3")
    );
    assert!(rig.words().contains(&"resync 3 3".to_string()));
    // The connection did not start again: the app was told `Connected` once.
    assert_eq!(rig.words().iter().filter(|w| *w == "connected").count(), 1);
}

#[test]
fn a_gap_or_a_marker_while_live_subscribes_again_on_the_same_transport() {
    let mut rig = refused_three_times();
    rig.answer([changes(9, &[8, 9], false), changes(9, &[], false)]);
    rig.advance(common::BACKOFF_MS);
    rig.effects(vec![Effect::Subscribe { after_seq: 6 }]);
    rig.settle_all();
    assert_eq!(
        rig.paths().last().map(String::as_str),
        Some("/v1/files/f/changes?after=6")
    );
    assert_eq!(rig.opens().len(), 3, "no socket");
}

#[test]
fn the_polling_of_a_connection_the_app_took_down_ends_with_it() {
    let mut rig = refused_three_times();
    rig.answer([changes(8, &[8], false)]);
    rig.advance(common::BACKOFF_MS);
    let polls = rig.paths().iter().filter(|p| p.contains("changes")).count();
    rig.effects(vec![Effect::Reconnect { after_ms: 60_000 }]);
    rig.settle_all();
    rig.answer(quiet(8, 40));
    rig.advance(30_000);
    assert_eq!(
        rig.paths().iter().filter(|p| p.contains("changes")).count(),
        polls
    );
}

#[test]
fn a_halted_app_stops_the_polling() {
    let mut rig = refused_three_times();
    rig.answer(quiet(7, 40));
    rig.advance(common::BACKOFF_MS);
    rig.app_is(Connection::Halted);
    rig.settle_all();
    let polls = rig.paths().iter().filter(|p| p.contains("changes")).count();
    rig.advance(30_000);
    assert_eq!(
        rig.paths().iter().filter(|p| p.contains("changes")).count(),
        polls
    );
}

#[test]
fn a_poll_asks_for_the_changes_of_the_file_with_a_get_and_no_credential_of_its_own() {
    let mut rig = refused_three_times();
    rig.answer(quiet(7, 3));
    rig.advance(common::BACKOFF_MS);
    rig.advance(POLL_MS);
    for fetch in rig.fetches.iter().filter(|f| f.path.contains("changes")) {
        assert_eq!(fetch.method, Method::Get);
        assert_eq!(fetch.body, None);
        assert!(fetch.path.starts_with("/v1/files/f/changes?after="));
        assert!(!fetch.path.contains("token"));
    }
}

#[test]
fn a_long_backlog_is_drained_a_few_pages_a_cycle_so_what_the_app_queued_is_not_left_waiting() {
    let mut rig = refused_three_times();
    // 30 pages, each with one new op and a page after it.
    rig.answer((8..=37u64).map(|n| changes(40, &[n], n < 37)));
    rig.clock.advance(common::BACKOFF_MS);
    let is_poll = |f: &meldframe_net_core::link::Fetch| f.path.contains("changes");
    let mut per_cycle = Vec::new();
    // Cycles by hand until the backlog has started, then the shell queues an op between two cycles.
    while !rig.fetches.iter().any(is_poll) {
        rig.cycle();
    }
    let polls_before_op = rig.fetches.iter().filter(|f| is_poll(f)).count();
    assert_eq!(
        polls_before_op, POLLS_PER_CYCLE as usize,
        "one cycle's worth"
    );
    rig.answers.push_front(Ok((200, "{}".into())));
    rig.effects(vec![Effect::SendOps {
        ops: vec![op("late")],
    }]);
    let mark = rig.fetches.len();
    rig.cycle();
    assert_eq!(
        (rig.fetches[mark].method, rig.fetches[mark].path.as_str()),
        (Method::Post, "/v1/files/f/tools/apply_commands"),
        "the op goes first in the next cycle, behind no more than one cycle of polls"
    );
    for _ in 0..30 {
        let before = rig.fetches.len();
        rig.cycle();
        per_cycle.push(rig.fetches.len() - before);
        if rig.sleep != Some(0) {
            break;
        }
    }
    assert_eq!(rig.fetches.iter().filter(|f| is_poll(f)).count(), 30);
    assert_eq!(rig.seq, 37, "the whole backlog is read");
    assert!(
        per_cycle.iter().all(|n| *n <= POLLS_PER_CYCLE as usize),
        "{per_cycle:?}"
    );
}
