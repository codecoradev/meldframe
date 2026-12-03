//! The Export section and the Export dialog in the editor root (E8.3.7, E8.3.3), through Rune's headless runtime and the real app
//! layer: the section is at the foot of the Design side for the one selected frame and nowhere else, the dialog opens from its button and
//! closes with its Close, Escape and the scrim and gives the focus back, it stays when the card folds, its tab and its line are the
//! shell's view state and start again with every dialog, Copy and Save answer through the null adapters of `meldframe-io-core` (no
//! platform adapter exists), Export as PNG hands the transport an `Effect::Raster` that nothing draws yet, Review closes the dialog and
//! shows the Activity tab, and the plain keys do nothing to the selection behind it. The crate's own rules are `export-ui-rune`'s
//! tests. Headless on Linux: no macOS window, no GPU, no real clipboard or file dialog.

use meldframe_app::{Action, Panel, RightTab};
use meldframe_io_core::{IoError, NullClipboard};
use rune::{Key, KeyEvent, Mods, PhysicalKeyCode};

#[allow(dead_code)]
mod common;
use common::design::*;

fn dialog_open(rt: &Rt) -> bool {
    rt.state.app().state().export.dialog.is_some()
}

fn opened(select: &[&str]) -> Rt {
    let mut rt = window_tall(select);
    click(&mut rt, "export-html");
    rt
}

#[test]
fn the_section_is_under_the_properties_panel_for_one_frame_and_nowhere_else() {
    let rt = window_tall(&["root"]);
    let card = must(&rt, "right-card");
    let section = must(&rt, "export-section");
    assert!(inside(&section, &card));
    assert!(
        section.rect[1] > must(&rt, "properties").rect[1],
        "after the Properties panel, as the web copy's"
    );
    for select in [&[][..], &["r1"][..], &["r1", "r2"][..], &["t1"][..]] {
        let rt = window_tall(select);
        assert!(
            element(&rt, "export-section").is_none(),
            "{select:?}: no frame, no section"
        );
    }
    // The section is on the Design side: the Activity tab shows none.
    let mut rt = window_tall(&["root"]);
    click(&mut rt, "tab-activity");
    assert!(element(&rt, "export-section").is_none());
}

#[test]
fn the_dialog_opens_from_its_button_and_closes_three_ways_with_the_focus_going_back() {
    let mut rt = window_tall(&["root"]);
    assert!(!dialog_open(&rt) && element(&rt, "export-dialog").is_none());
    click(&mut rt, "export-html");
    assert!(dialog_open(&rt) && element(&rt, "export-dialog").is_some());
    assert_eq!(
        focused(&rt).as_deref(),
        Some("tab-html"),
        "the selected tab has the focus"
    );
    press(&mut rt, Key::Escape);
    assert!(!dialog_open(&rt) && element(&rt, "export-dialog").is_none());
    assert_eq!(focused(&rt).as_deref(), Some("export-html"));
    click(&mut rt, "export-html");
    click(&mut rt, "export-close");
    assert!(!dialog_open(&rt));
    assert_eq!(focused(&rt).as_deref(), Some("export-html"));
    click(&mut rt, "export-html");
    let scrim = must(&rt, "export-dialog");
    rt.pointer_down(2.0, 2.0);
    rt.pointer_up(2.0, 2.0);
    settle(&mut rt);
    assert!(
        !dialog_open(&rt),
        "a press outside it closes it: {:?}",
        scrim.rect
    );
}

#[test]
fn the_dialog_stays_when_the_card_folds_and_follows_the_view_state_of_the_shell() {
    let mut rt = opened(&["root"]);
    click(&mut rt, "tab-png");
    assert!(
        element(&rt, "export-png-tab").is_some(),
        "the PNG tab is view state"
    );
    act(
        &mut rt,
        vec![Action::TogglePanel {
            panel: Panel::Properties,
        }],
    );
    assert!(element(&rt, "right-card").is_none());
    assert!(
        element(&rt, "export-dialog").is_some(),
        "the dialog is the app layer's state and stays"
    );
    assert!(
        element(&rt, "export-png-tab").is_some(),
        "and keeps its tab"
    );
    // Closed and opened again, it starts on the HTML tab: a close from outside the dialog is forgotten at the next sync.
    act(
        &mut rt,
        vec![
            Action::CloseExport {},
            Action::TogglePanel {
                panel: Panel::Properties,
            },
        ],
    );
    click(&mut rt, "export-html");
    assert!(element(&rt, "export-html-tab").is_some() && element(&rt, "export-png-tab").is_none());
}

#[test]
fn copy_and_save_say_in_words_that_this_window_cannot_and_send_nothing() {
    let mut rt = opened(&["root"]);
    assert_eq!(text_under(&rt, "export-said"), None);
    let before = rt.state.outbox().len();
    click(&mut rt, "export-copy");
    let want = export_ui_rune::words::copy_failed(IoError::Unavailable);
    assert_eq!(
        text_under(&rt, "export-said").as_deref(),
        Some(want),
        "the null clipboard"
    );
    // The null adapters are what the traits give a platform that has none.
    assert!(meldframe_io_core::Clipboard::copy_text(&NullClipboard, "x").is_err());
    click(&mut rt, "export-save");
    let want = export_ui_rune::words::save_failed(IoError::Unavailable);
    assert_eq!(
        text_under(&rt, "export-said").as_deref(),
        Some(want),
        "the null file dialog"
    );
    assert!(dialog_open(&rt), "the dialog stays");
    assert_eq!(
        rt.state.outbox().len(),
        before,
        "nothing went to the transport"
    );
}

#[test]
fn export_as_png_hands_the_transport_a_raster_request_that_nothing_draws_yet() {
    let mut rt = window_tall(&["root"]);
    let before = rt.state.outbox().len();
    click(&mut rt, "export-png");
    let new = &rt.state.outbox()[before..];
    assert!(
        new.iter().any(|e| is_effect(e, "Raster")),
        "an Effect::Raster is asked of the transport: {new:?}"
    );
    // Known gap (E8.3.8): no shell draws or saves the image, so the press makes no file.
    assert!(!dialog_open(&rt));
}

#[test]
fn review_closes_the_dialog_and_shows_the_activity_tab_of_the_open_card() {
    let mut rt = window_tall(&["root"]);
    act(
        &mut rt,
        vec![batches(
            vec![header(1, "agent:claude", "b1", None)],
            2,
            true,
        )],
    );
    click(&mut rt, "export-html");
    assert!(
        element(&rt, "export-review").is_some(),
        "the note about a review is there with a count"
    );
    act(
        &mut rt,
        vec![Action::TogglePanel {
            panel: Panel::Properties,
        }],
    );
    click(&mut rt, "export-review-open");
    assert!(!dialog_open(&rt));
    assert!(
        rt.state.app().state().panels.properties,
        "the right card opened"
    );
    assert_eq!(rt.state.app().state().right_tab, RightTab::Activity);
    assert!(element(&rt, "activity").is_some());
}

#[test]
fn the_plain_keys_do_nothing_to_the_selection_behind_the_open_dialog() {
    let mut rt = opened(&["row"]);
    let (nodes, ops) = (rt.state.app().nodes().len(), ops(&rt).len());
    for key in [Key::Delete, Key::Backspace, Key::Right, Key::Down] {
        press(&mut rt, key);
    }
    assert_eq!(rt.state.app().nodes().len(), nodes, "no node was deleted");
    assert_eq!(
        common::design::ops(&rt).len(),
        ops,
        "nothing was moved or sent"
    );
    assert!(dialog_open(&rt));
}

#[test]
fn the_section_and_the_dialog_are_goldens_that_are_stable_across_two_runs() {
    golden_subtree("design_export_section.json", "export-section", || {
        window_tall(&["root"])
    });
    golden_subtree("design_export_dialog.json", "export-dialog", || {
        opened(&["root"])
    });
}

/// Control and K, as the window sends it: the key, the physical code and the primary modifier of a PC.
fn ctrl_k(rt: &mut Rt) {
    rt.key_with(
        KeyEvent {
            key: Key::Command('k'),
            mods: Mods {
                cmd: true,
                ctrl: true,
                ..Mods::default()
            },
        },
        PhysicalKeyCode::KeyK,
        None,
    );
    settle(rt);
}

/// Run an entry of the palette as a person does: Control and K, the text, Enter.
fn palette_run(rt: &mut Rt, query: &str) {
    ctrl_k(rt);
    for _ in 0..30 {
        rt.frame(1.0 / 60.0);
    }
    press(rt, Key::Text(query.into()));
    press(rt, Key::Enter);
}

/// A known interaction, pinned and not changed here (E8.3.3): the app layer shuts the palette only while a dialog is open
/// (`dialog_open`), and the question before a revert (`confirm`) is not one, so the palette opens over the question and its Export
/// entry opens the dialog with the question still held. Both are the app layer's state and both are drawn, the question above the
/// dialog with the focus on its Cancel; each Escape closes the one on top and the focus comes down to the Revert that asked.
#[test]
fn a_palette_export_entry_run_over_the_revert_question_leaves_both_layers_consistent() {
    let mut rt = window_tall(&["root"]);
    open_activity(&mut rt);
    act(
        &mut rt,
        vec![
            remote_add(1, "agent:claude", "b1", "n1", "Hero"),
            batch_frame(header(1, "agent:claude", "b1", None), 1),
        ],
    );
    let revert = activity_ui_rune::keys::batch("revert", "agent:claude", "b1");
    click(&mut rt, &revert);
    palette_run(&mut rt, "export");
    let state = rt.state.app().state();
    assert_eq!(state.overlay, None, "the palette closed itself");
    assert!(state.confirm.is_some(), "the question is still held");
    assert!(dialog_open(&rt), "the dialog opened");
    let keys = all_keys(&rt);
    let at = |n: &str| {
        keys.iter()
            .position(|k| k == n)
            .unwrap_or_else(|| panic!("no {n}"))
    };
    assert!(
        at("question-dialog") > at("export-dialog"),
        "the question is drawn above the dialog"
    );
    assert_eq!(focused(&rt).as_deref(), Some("question-cancel"));
    // The first Escape answers the question; the dialog stays and holds the focus.
    press(&mut rt, Key::Escape);
    assert!(rt.state.app().state().confirm.is_none());
    assert!(element(&rt, "question-dialog").is_none());
    assert!(dialog_open(&rt) && element(&rt, "export-dialog").is_some());
    assert_eq!(focused(&rt).as_deref(), Some("tab-html"));
    // The second closes the dialog, and the focus is back on the Revert that began it.
    press(&mut rt, Key::Escape);
    assert!(!dialog_open(&rt) && element(&rt, "export-dialog").is_none());
    assert_eq!(focused(&rt).as_deref(), Some(revert.as_str()));
}
