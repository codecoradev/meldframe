//! Taking the socket back (E8.4.2, box 1): while the link polls it tries the socket on the side, and goes back to it when it works.

mod common;

use common::{Rig, changes};
use meldframe_net_core::link::{
    Fallback, POLL_MS, PROBE_ATTEMPT_MS, PROBE_FIRST_MS, PROBE_MAX_MS, SocketCmd, SocketEvent,
    Transport,
};

/// A link that polls (three socket attempts closed) with a quiet file at 7, and the polls answered for a long time.
fn polling() -> Rig {
    let mut rig = Rig::new(Fallback::AFTER_THREE);
    rig.start(7);
    for attempt in 1..=3u64 {
        rig.say(attempt, SocketEvent::Closed);
        if attempt < 3 {
            rig.advance(common::BACKOFF_MS);
        }
    }
    rig.answer(std::iter::repeat_with(|| changes(7, &[], false)).take(2_000));
    rig.advance(common::BACKOFF_MS);
    assert_eq!(rig.link.transport(), Transport::Poll);
    rig
}

/// Move the clock in poll-sized steps so every poll is made on the way.
fn run(rig: &mut Rig, ms: u64) {
    let mut left = ms;
    while left > 0 {
        let step = left.min(POLL_MS);
        rig.advance(step);
        left -= step;
    }
}

#[test]
fn the_socket_is_tried_on_the_side_a_minute_after_polling_came_up() {
    let mut rig = polling();
    let opened = rig.opens().len();
    run(&mut rig, PROBE_FIRST_MS - POLL_MS);
    assert_eq!(rig.opens().len(), opened, "not yet");
    run(&mut rig, POLL_MS);
    let opens = rig.opens();
    assert_eq!(opens.len(), opened + 1);
    assert_eq!(
        opens.last().map(|o| o.1),
        Some(7),
        "from the cursor, never from 0"
    );
    let polls = rig.paths().iter().filter(|p| p.contains("changes")).count();
    run(&mut rig, POLL_MS);
    assert!(
        rig.paths().iter().filter(|p| p.contains("changes")).count() > polls,
        "polling goes on beside the probe"
    );
}

#[test]
fn a_probe_that_subscribes_takes_the_connection_and_polling_ends_and_the_app_hears_nothing() {
    let mut rig = polling();
    run(&mut rig, PROBE_FIRST_MS);
    let (id, _) = *rig.opens().last().expect("a probe");
    rig.take_words();
    let epoch_cmds = rig.cmds.len();
    rig.subscribed(id);
    assert_eq!(rig.link.transport(), Transport::Socket);
    assert!(rig.take_words().is_empty(), "the app's connection is one");
    let polls = rig.paths().iter().filter(|p| p.contains("changes")).count();
    run(&mut rig, 3 * POLL_MS);
    assert_eq!(
        rig.paths().iter().filter(|p| p.contains("changes")).count(),
        polls
    );
    assert!(
        rig.cmds[epoch_cmds..]
            .iter()
            .all(|c| !matches!(c, SocketCmd::Close { .. })),
        "the probe is kept"
    );
    // An event on the socket now reaches the app as on any socket.
    rig.say(
        id,
        SocketEvent::Text(
            r#"{"type":"event","room":"f","seq":8,"actor":"a","key":"k8","command":{"type":"removeNode","id":"x"}}"#
                .into(),
        ),
    );
    assert_eq!(rig.words(), ["event 8"]);
}

#[test]
fn a_socket_taken_back_that_is_lost_is_an_ordinary_loss() {
    let mut rig = polling();
    run(&mut rig, PROBE_FIRST_MS);
    let (id, _) = *rig.opens().last().expect("a probe");
    rig.subscribed(id);
    rig.take_words();
    rig.say(id, SocketEvent::Closed);
    assert_eq!(rig.words(), ["disconnected"]);
    assert_eq!(
        rig.link.transport(),
        Transport::Socket,
        "the socket is tried first again"
    );
    rig.advance(common::BACKOFF_MS);
    assert_eq!(rig.opens().last().map(|o| o.1), Some(rig.seq));
}

#[test]
fn a_probe_that_closes_or_fails_changes_nothing_for_the_app_and_the_next_is_twice_as_far() {
    let mut rig = polling();
    run(&mut rig, PROBE_FIRST_MS);
    let (id, _) = *rig.opens().last().expect("a probe");
    rig.take_words();
    rig.say(id, SocketEvent::Closed);
    assert!(rig.closes().contains(&id));
    let opened = rig.opens().len();
    assert_eq!(rig.link.transport(), Transport::Poll);
    assert!(
        !rig.words().contains(&"disconnected".to_string()),
        "{:?}",
        rig.words()
    );
    let at = 2 * PROBE_FIRST_MS;
    run(&mut rig, at - 2 * POLL_MS);
    assert_eq!(rig.opens().len(), opened);
    run(&mut rig, 2 * POLL_MS);
    assert_eq!(
        rig.opens().len(),
        opened + 1,
        "the second probe, a wait of two minutes"
    );
}

#[test]
fn a_probe_that_is_never_answered_is_given_up_after_its_attempt() {
    let mut rig = polling();
    run(&mut rig, PROBE_FIRST_MS);
    let (id, _) = *rig.opens().last().expect("a probe");
    run(&mut rig, PROBE_ATTEMPT_MS - POLL_MS);
    assert!(!rig.closes().contains(&id));
    run(&mut rig, POLL_MS);
    assert!(rig.closes().contains(&id));
    assert_eq!(rig.link.transport(), Transport::Poll);
}

#[test]
fn the_wait_between_probes_is_capped() {
    let mut rig = polling();
    let mut wait = PROBE_FIRST_MS;
    for _ in 0..6 {
        run(&mut rig, wait);
        let (id, _) = *rig.opens().last().expect("a probe");
        rig.say(id, SocketEvent::Failed);
        wait = (wait * 2).min(PROBE_MAX_MS);
    }
    assert_eq!(wait, PROBE_MAX_MS);
    let opened = rig.opens().len();
    run(&mut rig, PROBE_MAX_MS - POLL_MS);
    assert_eq!(rig.opens().len(), opened);
    run(&mut rig, POLL_MS);
    assert_eq!(rig.opens().len(), opened + 1);
}

#[test]
fn what_a_probe_says_before_it_is_subscribed_is_not_read() {
    let mut rig = polling();
    run(&mut rig, PROBE_FIRST_MS);
    let (id, _) = *rig.opens().last().expect("a probe");
    rig.take_words();
    rig.say(
        id,
        SocketEvent::Text(
            r#"{"type":"event","room":"f","seq":8,"actor":"a","key":"k8","command":{"type":"removeNode","id":"x"}}"#
                .into(),
        ),
    );
    assert!(
        rig.words().iter().all(|w| w != "event 8"),
        "{:?}",
        rig.words()
    );
}

#[test]
fn a_link_that_started_on_polling_never_probes() {
    let mut rig = Rig::new(Fallback::FROM_THE_START);
    rig.answer([common::snapshot(7)]);
    rig.answer(std::iter::repeat_with(|| changes(7, &[], false)).take(2_000));
    rig.settle_all();
    run(&mut rig, 3 * PROBE_FIRST_MS);
    assert!(rig.opens().is_empty());
}

#[test]
fn a_probe_is_not_made_while_the_connection_is_down() {
    let mut rig = polling();
    // A poll gets no answer: the connection is lost, and the app waits out its backoff before it subscribes again.
    rig.answers.clear();
    run(&mut rig, PROBE_FIRST_MS - 2 * POLL_MS);
    let opened = rig.opens().len();
    run(&mut rig, 3 * POLL_MS);
    assert_eq!(
        rig.opens().len(),
        opened,
        "a link that is not connected has no probe"
    );
    assert_eq!(rig.link.transport(), Transport::Poll);
}
