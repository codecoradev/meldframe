//! A deleted file on the live socket (ADR-0029, slice 2): the server sends the frame `fileDeleted` and closes with the code 4404, and
//! a client does not connect to that file again by itself. The link tells the app once, and never says the connection was lost, so the
//! app's backoff and its reconnect do not start.

mod common;

use common::Rig;
use meldframe_app_model::state::Connection;
use meldframe_net_core::link::{Fallback, SocketEvent};

fn live_rig() -> Rig {
    let mut rig = Rig::new(Fallback::OFF);
    rig.start(7);
    rig.subscribed(1);
    rig.take_words();
    rig
}

fn deleted(words: &[String]) -> usize {
    words
        .iter()
        .filter(|w| w.starts_with("action Files") && w.contains("Deleted"))
        .count()
}

#[test]
fn the_file_deleted_frame_is_the_app_layers_deleted_step_and_not_a_lost_connection() {
    let mut rig = live_rig();
    rig.say(
        1,
        SocketEvent::Text(r#"{"type":"fileDeleted","room":"f"}"#.into()),
    );
    let words = rig.words();
    assert_eq!(deleted(&words), 1, "{words:?}");
    assert!(!words.contains(&"disconnected".to_string()), "{words:?}");
}

#[test]
fn a_close_with_4404_tells_the_app_once_closes_the_socket_and_opens_none_again() {
    let mut rig = live_rig();
    rig.say(1, SocketEvent::Gone);
    let words = rig.take_words();
    assert_eq!(deleted(&words), 1, "{words:?}");
    assert!(!words.contains(&"disconnected".to_string()), "{words:?}");
    assert_eq!(rig.closes(), [1]);
    // The app halts on it: neither a timer nor a tick asks for another socket.
    rig.app_is(Connection::Halted);
    rig.advance(120_000);
    assert_eq!(
        rig.opens().len(),
        1,
        "no socket after the first: {:?}",
        rig.opens()
    );
    assert_eq!(deleted(&rig.words()), 0);
}

#[test]
fn the_frame_and_the_close_that_follows_it_leave_the_app_halted_and_quiet() {
    let mut rig = live_rig();
    rig.say(
        1,
        SocketEvent::Text(r#"{"type":"fileDeleted","room":"f"}"#.into()),
    );
    rig.app_is(Connection::Halted);
    rig.settle_all();
    rig.take_words();
    // The socket is dropped when the app halts, so what it says after that is ignored.
    rig.say(1, SocketEvent::Gone);
    rig.say(1, SocketEvent::Closed);
    assert!(rig.words().is_empty(), "{:?}", rig.words());
    assert_eq!(rig.opens().len(), 1);
}
