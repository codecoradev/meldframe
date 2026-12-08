//! When the shell brings the fields of the Properties and Variables panels in step with the app layer (E8.3.3): after every way an
//! action reaches the app layer (a key, an entry of the palette, a burst from the server, the layout flag), not for a change that
//! touches nothing the Properties panel reads, once for a burst, and not while the Design body is not drawn. Headless on Linux, through
//! the real app layer.

use meldframe_app::{Action, ActivityOp, Panel, RightTab};
use meldframe_desktop::State;
use meldframe_protocol::NodePatch;
use rune::{Key, KeyEvent, Mods, PhysicalKeyCode};
use serde_json::json;

#[allow(dead_code)]
mod common;
use common::design::*;

fn width(w: f64) -> NodePatch {
    NodePatch {
        w: Some(w),
        ..NodePatch::default()
    }
}

fn pointer_move(x: f64) -> Action {
    serde_json::from_value(
        json!({"type": "pointer", "input": {"phase": "move", "x": x, "y": 5.0,
        "modifiers": {"shift": false, "alt": false, "ctrl": false, "meta": false}, "atMs": 1}}),
    )
    .expect("a pointer action")
}

fn tab(rt: &mut Rt, tab: RightTab) {
    act(
        rt,
        vec![Action::Activity {
            op: ActivityOp::SetTab { tab },
        }],
    );
}

#[test]
fn a_pointer_move_or_a_tick_that_changes_nothing_the_panel_reads_does_not_sync_it_and_a_change_of_the_node_does()
 {
    let mut rt = window(&["r1"]);
    enter(&mut rt, "prop-w", "99");
    let before = rt.state.panel_syncs();
    act(
        &mut rt,
        vec![
            pointer_move(500.0),
            pointer_move(520.0),
            Action::Tick { now_ms: 5 },
        ],
    );
    let after = rt.state.panel_syncs();
    assert_eq!(
        after.0, before.0,
        "the Properties panel was not built again"
    );
    assert!(
        after.1 > before.1,
        "the Variables side is synced every time"
    );
    assert_eq!(shown(&rt, "prop-w"), "99", "and the draft was not touched");
    act(
        &mut rt,
        vec![from_another_actor(1, patch("r1", width(321.0)))],
    );
    assert_eq!(
        rt.state.panel_syncs().0,
        after.0 + 1,
        "a change of the node is"
    );
    assert_eq!(shown(&rt, "prop-w"), "321");
}

#[test]
fn a_burst_of_actions_is_synced_once_and_the_field_ends_at_the_last_state() {
    let mut rt = window(&["r1"]);
    let before = rt.state.panel_syncs();
    rt.update(|s, _| {
        s.apply_all(
            (1..=3)
                .map(|n| from_another_actor(n, patch("r1", width(f64::from(n as u32) * 11.0))))
                .collect(),
        );
    });
    settle(&mut rt);
    assert_eq!(shown(&rt, "prop-w"), "33", "the last of the three");
    assert_eq!(rt.state.panel_syncs().0, before.0 + 1, "built again once");
    // The control: the same three one by one are three syncs.
    let mut rt = window(&["r1"]);
    let before = rt.state.panel_syncs();
    act(
        &mut rt,
        (1..=3)
            .map(|n| from_another_actor(n, patch("r1", width(f64::from(n as u32) * 11.0))))
            .collect(),
    );
    assert_eq!(rt.state.panel_syncs().0, before.0 + 3);
    assert_eq!(shown(&rt, "prop-w"), "33");
}

#[test]
fn undo_by_key_and_by_a_palette_entry_leave_the_field_at_the_app_layers_text() {
    for mac in [false, true] {
        let command = Mods {
            cmd: true,
            ctrl: !mac,
            logo: mac,
            ..Mods::default()
        };
        // The key: the field is committed and left for a button (a focused field keeps Control or Command and Z for its own text
        // undo), so the focus is on a control and the key is the window's.
        let mut rt = window_on(&["r1"], mac);
        enter(&mut rt, "prop-w", "120");
        press(&mut rt, Key::Enter);
        click(&mut rt, "toggle-variables");
        assert_eq!(shown(&rt, "prop-w"), "120");
        rt.key_with(
            KeyEvent {
                key: Key::Command('z'),
                mods: command,
            },
            PhysicalKeyCode::KeyZ,
            None,
        );
        settle(&mut rt);
        assert_eq!(shown(&rt, "prop-w"), "100", "mac {mac}: undone by the key");

        // The palette: Command or Control and K, the word, Enter.
        let mut rt = window_on(&["r1"], mac);
        enter(&mut rt, "prop-w", "120");
        press(&mut rt, Key::Enter);
        rt.key_with(
            KeyEvent {
                key: Key::Command('k'),
                mods: command,
            },
            PhysicalKeyCode::KeyK,
            None,
        );
        settle(&mut rt);
        for ch in "undo".chars() {
            press(&mut rt, Key::Text(ch.to_string()));
        }
        press(&mut rt, Key::Enter);
        assert_eq!(
            rt.state.app().state().overlay,
            None,
            "mac {mac}: the entry ran and the palette closed"
        );
        assert_eq!(
            shown(&rt, "prop-w"),
            "100",
            "mac {mac}: undone by the entry"
        );
    }
}

#[test]
fn a_fresh_state_draws_both_panels_with_the_app_layers_text_after_its_first_frame() {
    // `State::standalone` is what the browser build starts from, and a field with no draft shows the app layer's text. The first
    // frame already dispatches (the canvas reports its size), so this does not prove that `State::of` itself needs no sync: it says
    // what the person sees after the first frame.
    let mut rt = meldframe_desktop::headless::runtime_of(
        meldframe_desktop::editor::Root::Editor,
        WINDOW,
        || State::standalone(file()).expect("the file loads"),
    );
    settle(&mut rt);
    assert_eq!(shown(&rt, "var-search"), "");
    assert_eq!(must(&rt, "var-count").text.as_deref(), Some("0 of 0"));
    assert!(element(&rt, "properties-empty").is_some());
    act(
        &mut rt,
        vec![Action::Select {
            ids: vec!["r1".into()],
        }],
    );
    assert_eq!(shown(&rt, "prop-w"), "100");
}

#[test]
fn the_layout_flag_syncs_the_panel_it_changes_what_a_node_says_of_its_place() {
    let mut rt = window(&["kid"]);
    let locked = |rt: &Rt| {
        rt.state
            .app()
            .state()
            .properties
            .as_ref()
            .map(|p| p.position_locked)
    };
    // The shell starts with "Auto layout on canvas" on, so the flow decides the place of a child from the start.
    assert_eq!(locked(&rt), Some(true));
    let before = rt.state.panel_syncs().0;
    rt.update(|s, _| s.set_layout_on_canvas(false));
    assert_eq!(
        locked(&rt),
        Some(false),
        "the stored place is the child's own with the flag off"
    );
    assert_eq!(
        rt.state.panel_syncs().0,
        before + 1,
        "and the panel was synced by the call itself"
    );
}

#[test]
fn the_properties_panel_is_not_built_while_the_card_is_folded_or_on_the_activity_tab_and_the_dialogs_still_show()
 {
    let mut rt = window(&["r1"]);
    // The bind picker is the app layer's state and is built by the panel into the layer above the page: it shows only with the panel.
    click(&mut rt, "prop-opacity-bind");
    assert!(element(&rt, "picker").is_some());
    act(
        &mut rt,
        vec![Action::Manage {
            op: meldframe_app::ManageOp::Open {},
        }],
    );
    // The modal manage view is above the page: the card goes by actions, as the dialog would let nothing else be pressed.
    tab(&mut rt, RightTab::Activity);
    assert!(
        rt.state.app().state().picker.is_some(),
        "the app layer still holds it"
    );
    assert!(
        element(&rt, "picker").is_none(),
        "the panel was not built, so its picker is not drawn"
    );
    assert!(
        element(&rt, "manage").is_some(),
        "the dialogs of the Variables section are"
    );
    tab(&mut rt, RightTab::Design);
    assert!(
        element(&rt, "picker").is_some(),
        "and it is there again with the panel"
    );
    act(
        &mut rt,
        vec![Action::TogglePanel {
            panel: Panel::Properties,
        }],
    );
    assert!(
        element(&rt, "picker").is_none(),
        "a folded card builds no panel either"
    );
    assert!(element(&rt, "manage").is_some());
}

#[test]
fn the_weight_menu_is_closed_when_the_body_comes_back() {
    let mut rt = window(&["t1"]);
    click(&mut rt, "prop-fontWeight");
    assert!(element(&rt, "weight-100").is_some(), "open");
    tab(&mut rt, RightTab::Activity);
    tab(&mut rt, RightTab::Design);
    assert!(
        element(&rt, "weight-100").is_none(),
        "closed: the panel forgot it while its body was not drawn"
    );
    assert_eq!(
        shown(&rt, "prop-w"),
        "100",
        "and the fields are the app layer's"
    );
}
