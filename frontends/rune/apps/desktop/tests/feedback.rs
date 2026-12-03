//! The feedback layer in the editor root (E8.3.3), through Rune's headless runtime and the real app layer: the banners of the
//! connection over the canvas with Retry now and Reload, the toast for what the app layer refused (and not twice when the Activity
//! panel says it), its time, and the empty state of a file with no frame and its Add a frame. The crate's own rules are
//! `feedback-ui-rune`'s tests. Headless on Linux: no macOS window, no GPU, no real clock (the toast reads one the test moves).

use feedback_ui_rune::keys;
use meldframe_app::{Action, Connection};
use meldframe_desktop::editor::{Root, spec};
use meldframe_desktop::headless;
use meldframe_desktop::{ADD_FRAME_ENTRY, State};
use meldframe_net::Config;
use rune::{Env, Pick};
use serde_json::json;
use std::sync::atomic::{AtomicU64, Ordering};

#[allow(dead_code)]
mod common;
use common::design::*;

/// The window's clock, which only a test moves.
static NOW: AtomicU64 = AtomicU64::new(1_000);

fn clock() -> u64 {
    NOW.load(Ordering::SeqCst)
}

/// The text of the toast that is up.
fn said(rt: &Rt) -> Option<String> {
    rt.state.toast_text()
}

/// The editor over the design file (a live connection, nothing selected) with the test's clock.
fn live() -> Rt {
    NOW.store(1_000, Ordering::SeqCst);
    let mut rt = headless::runtime_of(Root::Editor, WINDOW, || {
        let mut s = state(Vec::new());
        s.set_clock(clock);
        s
    });
    settle(&mut rt);
    rt
}

/// The editor over a file with no node at all, live.
fn empty() -> Rt {
    NOW.store(1_000, Ordering::SeqCst);
    let mut rt = headless::runtime_of(Root::Editor, WINDOW, || {
        let mut s = State::with_nodes(Vec::new(), true);
        s.set_clock(clock);
        s
    });
    settle(&mut rt);
    rt
}

/// An event of another actor that cannot apply to the file: the file and the server's events no longer fit, and the app halts.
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

#[test]
fn a_connection_that_is_not_live_says_so_over_the_canvas_and_retry_now_asks_to_reconnect() {
    let mut rt = live();
    assert!(element(&rt, &keys::banner("connection")).is_none());
    act(&mut rt, vec![Action::Disconnected {}]);
    let banner = must(&rt, &keys::banner("connection"));
    assert!(
        inside(&banner, &must(&rt, "canvas-host")),
        "the banner is over the canvas"
    );
    assert!(element(&rt, keys::RETRY).is_some());
    let before = rt.state.outbox().len();
    click(&mut rt, keys::RETRY);
    assert!(
        matches!(
            rt.state.app().state().connection,
            Connection::Reconnecting { .. }
        ),
        "{:?}",
        rt.state.app().state().connection
    );
    assert!(
        rt.state.outbox()[before..]
            .iter()
            .any(|e| is_effect(e, "Subscribe")),
        "the app asks the transport to open the socket from the last number"
    );
    assert!(
        element(&rt, keys::RETRY).is_none(),
        "no button while it tries"
    );
}

#[test]
fn a_halted_window_offers_reload_and_a_state_with_no_network_has_nothing_to_load() {
    let mut rt = live();
    diverge(&mut rt);
    assert!(element(&rt, &keys::banner("halted")).is_some());
    click(&mut rt, keys::RELOAD);
    assert_eq!(
        rt.state.app().state().connection,
        Connection::Halted,
        "nothing to start: the state stays as it was"
    );
}

#[test]
fn reload_starts_the_file_again_on_a_fresh_app() {
    NOW.store(1_000, Ordering::SeqCst);
    // A server that is not there: the network half starts, the load fails, and the app is whatever it makes of that. What the test
    // reads is the fresh app: the nodes it was given are gone and it is not halted.
    let config = Config::new(
        "http://127.0.0.1:1",
        "file_dev",
        "user:desktop",
        &"t".repeat(32),
    )
    .expect("a config");
    rune::text::set_system_fonts(false);
    let mut rt = rune::App::new(spec(Root::Editor, State::offline))
        .init(move || State::connect(config))
        .headless_runtime(WINDOW, Env::new(true, 1.0));
    settle(&mut rt);
    act(
        &mut rt,
        vec![
            Action::Reload {
                now_ms: 0,
                nodes: file(),
                variables: variables(),
                seq: 0,
                applied: Vec::new(),
            },
            Action::Connected { now_ms: 0 },
        ],
    );
    assert_eq!(rt.state.app().nodes().len(), file().len());
    diverge(&mut rt);
    click(&mut rt, keys::RELOAD);
    assert_ne!(rt.state.app().state().connection, Connection::Halted);
    assert!(rt.state.app().nodes().is_empty(), "a fresh app");
    assert!(element(&rt, &keys::banner("halted")).is_none());
}

#[test]
fn reload_gives_the_fresh_app_the_size_of_the_canvas_and_add_a_frame_lands_in_the_middle_of_it() {
    NOW.store(1_000, Ordering::SeqCst);
    let config = Config::new(
        "http://127.0.0.1:1",
        "file_dev",
        "user:desktop",
        &"t".repeat(32),
    )
    .expect("a config");
    rune::text::set_system_fonts(false);
    let mut rt = rune::App::new(spec(Root::Editor, State::offline))
        .init(move || State::connect(config))
        .headless_runtime(WINDOW, Env::new(true, 1.0));
    settle(&mut rt);
    act(
        &mut rt,
        vec![
            Action::Reload {
                now_ms: 0,
                nodes: file(),
                variables: variables(),
                seq: 0,
                applied: Vec::new(),
            },
            Action::Connected { now_ms: 0 },
        ],
    );
    let host = must(&rt, "canvas-host");
    let (w, h) = (f64::from(host.rect[2]), f64::from(host.rect[3]));
    assert!(w > 0.0 && h > 0.0);
    assert_eq!(rt.state.app().state().viewport.w, w);
    diverge(&mut rt);
    click(&mut rt, keys::RELOAD);
    assert!(rt.state.app().nodes().is_empty(), "a fresh app");
    // The canvas does not lay out again (it is the same element), so the size has to come from the shell.
    let viewport = rt.state.app().state().viewport;
    assert_eq!(
        (viewport.w, viewport.h),
        (w, h),
        "the fresh app knows the canvas"
    );
    // A file with no frame, live: Add a frame is centred on what the person sees. The real network half may take the connection away
    // between two frames (the server is not there), so this is done in one step and without a frame in between.
    rt.update(|s, _| {
        s.act(Action::Reload {
            now_ms: 0,
            nodes: Vec::new(),
            variables: variables(),
            seq: 0,
            applied: Vec::new(),
        });
        s.act(Action::Connected { now_ms: 0 });
        s.add_frame();
    });
    let nodes = rt.state.app().nodes();
    assert_eq!(nodes.len(), 1);
    let s = rt.state.app().state();
    let view = meldframe_camera::visible_world_rect(&s.camera, s.viewport);
    let (cx, cy) = (view.x + view.w / 2.0, view.y + view.h / 2.0);
    let (mx, my) = (nodes[0].x + nodes[0].w / 2.0, nodes[0].y + nodes[0].h / 2.0);
    assert!(
        (mx - cx).abs() < 1.0 && (my - cy).abs() < 1.0,
        "centred on the view: ({mx}, {my}) and ({cx}, {cy})"
    );
    assert!(view.w > 100.0, "the view has a size: {view:?}");
}

#[test]
fn a_refusal_is_said_in_a_toast_that_goes_by_itself_and_the_button_takes_it_away_sooner() {
    let mut rt = live();
    assert_eq!(said(&rt), None);
    refused_move(&mut rt);
    assert_eq!(said(&rt).as_deref(), Some("That node no longer exists."));
    assert!(
        inside(&must(&rt, keys::TOAST_REGION), &must(&rt, "canvas-host")),
        "over the canvas"
    );
    // The window is woken for the moment it goes: the poll asks for it.
    assert!(rt.wake_deadline().is_some(), "a wake is asked for");
    // Just short of its time it is still up; at its time it goes, on the next poll of the window.
    let up = meldframe_ui_rune::bound::duration_of(meldframe_ui_rune::bound::duration::NOTICE)
        .as_millis() as u64;
    NOW.store(1_000 + up - 1, Ordering::SeqCst);
    settle(&mut rt);
    assert!(said(&rt).is_some());
    NOW.store(1_000 + up, Ordering::SeqCst);
    settle(&mut rt);
    assert_eq!(said(&rt), None);
    refused_move(&mut rt);
    assert!(said(&rt).is_some());
    click(&mut rt, keys::TOAST_CLOSE);
    assert_eq!(said(&rt), None);
}

#[test]
fn a_refusal_the_activity_panel_says_in_its_own_line_is_not_said_twice() {
    let mut rt = live();
    open_activity(&mut rt);
    refused_move(&mut rt);
    assert_eq!(said(&rt), None, "the panel's line says it");
    assert_eq!(
        must(&rt, "message-text").text.as_deref(),
        Some("The server has no such batch."),
        "the panel has its own words for the code"
    );
    click(&mut rt, "tab-design");
    refused_move(&mut rt);
    assert!(
        said(&rt).is_some(),
        "with the panel off screen the toast does"
    );
}

#[test]
fn a_file_with_no_frame_gets_the_empty_state_and_add_a_frame_makes_one_in_the_middle_of_the_view() {
    let mut rt = empty();
    assert!(inside(&must(&rt, keys::EMPTY), &must(&rt, "canvas-host")));
    assert!(rt.state.app().nodes().is_empty());
    click(&mut rt, keys::ADD_FRAME);
    let nodes = rt.state.app().nodes();
    assert_eq!(nodes.len(), 1, "one frame");
    assert!(element(&rt, keys::EMPTY).is_none(), "and the state goes");
    let s = rt.state.app().state();
    let view = meldframe_camera::visible_world_rect(&s.camera, s.viewport);
    let (cx, cy) = (view.x + view.w / 2.0, view.y + view.h / 2.0);
    let node = &nodes[0];
    let (mx, my) = (node.x + node.w / 2.0, node.y + node.h / 2.0);
    assert!(
        (mx - cx).abs() < 1.0 && (my - cy).abs() < 1.0,
        "centred on the view: ({mx}, {my}) and ({cx}, {cy})"
    );
}

#[test]
fn the_entry_the_empty_states_button_asks_for_is_one_the_palette_has_and_it_makes_a_desktop_frame()
{
    let mut rt = empty();
    let entries = rt.state.app().palette("", false);
    let entry = entries
        .iter()
        .find(|e| e.id == ADD_FRAME_ENTRY)
        .unwrap_or_else(|| panic!("the palette has no entry {ADD_FRAME_ENTRY}"));
    assert!(entry.enabled, "live and editable");
    assert!(
        entry.detail.as_deref().is_some_and(|d| d.contains("1440")),
        "the Desktop preset: {:?}",
        entry.detail
    );
    rt.update(|s, _| s.add_frame());
    let nodes = rt.state.app().nodes();
    assert_eq!(nodes.len(), 1);
    assert_eq!((nodes[0].w, nodes[0].h), (1440.0, 900.0));
}

#[test]
fn the_empty_state_is_off_while_the_window_is_out_of_step_and_the_canvas_under_it_still_takes_the_pointer()
 {
    let mut rt = empty();
    let pick = Pick::new().interactive(true);
    let canvas = must(&rt, "canvas-host");
    let (x, y) = (canvas.rect[0] + 40.0, canvas.rect[1] + 40.0);
    let hit = rt.element_at_with(x, y, pick).expect("the canvas takes it");
    assert_eq!(hit.key(), Some("canvas-host"));
    act(&mut rt, vec![Action::Disconnected {}]);
    assert!(
        element(&rt, keys::EMPTY).is_some(),
        "still said while offline"
    );
    assert!(
        !must(&rt, keys::ADD_FRAME).focusable,
        "the button is off: the app layer drops an edit now"
    );
}

#[test]
fn the_layer_in_its_states_is_its_golden_and_the_same_bytes_twice() {
    golden_subtree("feedback_empty.json", "feedback", empty);
    golden_subtree("feedback_offline.json", "feedback", || {
        let mut rt = live();
        act(&mut rt, vec![Action::Disconnected {}]);
        rt
    });
    golden_subtree("feedback_toast.json", "feedback", || {
        let mut rt = live();
        refused_move(&mut rt);
        rt
    });
}
