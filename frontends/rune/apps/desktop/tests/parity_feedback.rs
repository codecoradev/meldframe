//! What the editor says about itself, through the editor root's window (E8.3.12, the Rune counterpart of
//! `packages/web-feedback/scripts/feedback-e2e.mjs`): the banners in their regions (warnings of the connection are a status, a page and
//! a file that no longer agree is an alert), Offline with Retry now and Reconnecting with none, the banner going when the connection is
//! back, the toast that says the same words twice as two messages, its Dismiss, and the three things the web script asks that the
//! shell does not do and that are pinned here as known gaps. What `feedback.rs` and `feedback_error.rs` already ask is not repeated:
//! the empty state and its Add a frame, the toast's time and the Activity panel's line, Reload on a fresh app, the error page for each
//! status and Try again. Headless on Linux, the real app layer; no macOS window, no screen reader. The web script's React chunk checks
//! have no Rune twin (there is no chunk to block); its sockets cut with Playwright are `net.rs`, which cuts a real socket.
//!
//! Known gaps, each a test that fails when the gap closes: a node whose image cannot be loaded says nothing (no shell code says the
//! words `image_problem` has, and no host loads an asset), a canvas that cannot start has no way to be said (the shell hands the
//! layer no canvas error), and an editor that cannot start is never the error page (the shell makes the page for a load only).

use feedback_ui_rune::keys;
use meldframe_app::{Action, Connection};
use meldframe_desktop::State;
use meldframe_desktop::editor::Root;
use meldframe_desktop::headless;
use serde_json::json;

#[allow(dead_code)]
mod common;
use common::design::*;

fn live() -> Rt {
    let mut rt = headless::runtime_of(Root::Editor, WINDOW, || state(Vec::new()));
    settle(&mut rt);
    rt
}

/// The key of the element that holds the element keyed `key`.
fn parent_key(rt: &Rt, key: &str) -> Option<String> {
    let all = rt.elements();
    let at = all
        .iter()
        .find(|e| e.key.as_deref() == Some(key) && !e.exiting)?
        .parent?;
    all[at].key.clone()
}

/// An event of another actor that the file cannot take: the two no longer fit and the app halts.
fn diverge(rt: &mut Rt) {
    let command =
        serde_json::from_value(json!({"type": "updateNode", "id": "ghost", "patch": {"x": 1.0}}))
            .expect("a command");
    act(rt, vec![from_another_actor(1, command)]);
    assert_eq!(rt.state.app().state().connection, Connection::Halted);
}

fn refused_move(rt: &mut Rt) {
    act(
        rt,
        vec![Action::Move {
            id: "missing".into(),
            x: 1.0,
            y: 1.0,
        }],
    );
}

/// The keys of the toasts that are on screen: a message is an element of its own.
fn toasts(rt: &Rt) -> Vec<String> {
    rt.elements()
        .into_iter()
        .filter(|e| !e.exiting)
        .filter_map(|e| e.key)
        .filter(|k| k.starts_with("notice-"))
        .collect()
}

#[test]
fn a_connection_that_is_lost_is_a_status_with_no_alert_and_the_page_that_no_longer_agrees_is_an_alert()
 {
    let mut rt = live();
    for region in [keys::ALERTS, keys::STATUSES, keys::TOAST_REGION] {
        assert!(element(&rt, region).is_some(), "{region} is always there");
    }
    assert_eq!(must(&rt, keys::ALERTS).role, "alert");
    assert_eq!(must(&rt, keys::STATUSES).role, "status");
    assert_eq!(must(&rt, keys::TOAST_REGION).role, "status");
    act(&mut rt, vec![Action::Disconnected {}]);
    assert_eq!(
        parent_key(&rt, &keys::banner("connection")).as_deref(),
        Some(keys::STATUSES),
        "the lost connection is a warning in the status region"
    );
    assert!(
        element(&rt, &keys::banner("halted")).is_none(),
        "and nothing is in the alert region"
    );
    let mut rt = live();
    diverge(&mut rt);
    assert_eq!(
        parent_key(&rt, &keys::banner("halted")).as_deref(),
        Some(keys::ALERTS),
        "a file the page no longer agrees with is an alert, with Reload"
    );
    assert!(element(&rt, keys::RELOAD).is_some_and(|b| b.focusable));
    assert!(
        element(&rt, &keys::banner("connection")).is_none(),
        "and the warning of the connection is not there beside it"
    );
}

#[test]
fn offline_has_retry_now_reconnecting_has_none_and_a_connection_that_is_back_takes_the_banner_away()
{
    let mut rt = live();
    act(&mut rt, vec![Action::Disconnected {}]);
    assert!(
        element(&rt, keys::RETRY).is_some_and(|b| b.focusable),
        "Offline offers Retry now"
    );
    click(&mut rt, keys::RETRY);
    assert!(matches!(
        rt.state.app().state().connection,
        Connection::Reconnecting { .. }
    ));
    assert!(
        element(&rt, &keys::banner("connection")).is_some() && element(&rt, keys::RETRY).is_none(),
        "Reconnecting is still a banner and has no button"
    );
    act(&mut rt, vec![Action::Connected { now_ms: 5 }]);
    assert_eq!(rt.state.app().state().connection, Connection::Live);
    assert!(
        element(&rt, &keys::banner("connection")).is_none(),
        "the banner goes when the connection is back"
    );
}

#[test]
fn the_same_words_said_twice_are_two_messages_and_dismiss_takes_one_away() {
    let mut rt = live();
    refused_move(&mut rt);
    let first = toasts(&rt);
    assert_eq!(first.len(), 1, "one message: {first:?}");
    let words = rt.state.toast_text();
    assert_eq!(words.as_deref(), Some("That node no longer exists."));
    refused_move(&mut rt);
    let second = toasts(&rt);
    assert_eq!(second.len(), 1);
    assert_eq!(rt.state.toast_text(), words, "the same words");
    assert_ne!(
        first, second,
        "a new element, so a screen reader reads it again"
    );
    assert_eq!(
        must(&rt, keys::TOAST_CLOSE).label.as_deref(),
        Some("Dismiss")
    );
    click(&mut rt, keys::TOAST_CLOSE);
    assert!(toasts(&rt).is_empty() && rt.state.toast_text().is_none());
}

/// The source of the desktop shell, comments left out: the same kind of check `default_root.rs` makes of the entry points, because
/// the thing it asks, that no code path exists, cannot be made to happen from a test.
fn shell_source() -> String {
    let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("src");
    let mut all = String::new();
    for entry in std::fs::read_dir(dir).expect("the source directory") {
        let path = entry.expect("an entry").path();
        if path.extension().is_some_and(|e| e == "rs") {
            for line in std::fs::read_to_string(&path)
                .expect("a source file")
                .lines()
            {
                if !line.trim_start().starts_with("//") {
                    all.push_str(line);
                    all.push('\n');
                }
            }
        }
    }
    all
}

/// The web script makes a node whose image the server does not hold and reads the toast (`asset_not_found`, once). The words exist
/// (`feedback_ui_rune::image_problem`, `toast.rs`) and nothing in the shell says them, because no host loads an asset
/// (`parity_image_fill.rs` pins that); when a host does, a failed asset is a toast and this test is replaced by one that asks it.
#[test]
fn known_gap_nothing_in_the_shell_says_an_image_could_not_be_loaded() {
    assert!(
        !shell_source().contains("image_problem"),
        "the shell says it now: ask the toast the way the web script does and drop this test"
    );
}

/// The web script starts a browser whose canvases have no drawing context and reads the error banner. The layer takes a canvas error
/// (`banners.rs` asks it); the shell gives it none, so a window whose renderer failed would show no banner. A window that cannot be
/// made at all is the flight recorder's (`flight.rs`), and a start that fails is never the error page: the shell makes that page for a
/// load that failed and no other (`Failure::Load`), where the web page makes one for a WASM module that does not load.
#[test]
fn known_gap_the_shell_hands_the_layer_no_canvas_error_and_makes_the_error_page_for_a_load_only() {
    let src = shell_source();
    assert!(
        src.contains("canvas_error: None"),
        "a canvas error is handed to the layer now: ask the banner in the window"
    );
    assert!(
        !src.contains("Failure::Start"),
        "a failed start is the error page now: ask it as the web script does"
    );
}
