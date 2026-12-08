//! The command palette through the editor root's window (E8.3.12, the Rune counterpart of `packages/web-shell/scripts/palette-e2e.mjs`),
//! with real key events and presses on the real app layer: the entries the app layer lists with the sizes of the frame presets and
//! the keys of the platform, a query that narrows the list and puts the best match first with its count, Enter on a match and on no
//! match, the arrows that skip an entry that cannot run, a preset that makes a frame of its size (all seven), Delete and Zoom in and
//! Undo run from the palette, Control and K over the Export dialog and in a field of the Properties panel, Escape giving the focus back
//! to the tool button that had it, and Control and K again closing. The palette's own rules and look are `command-ui-rune`'s tests and
//! its overlay rules in the bar's window are `overlays.rs`. Headless on Linux: no macOS window (Command and K are `keys.rs` and
//! `overlays.rs`), no screen reader.
//!
//! Not asked, and why: the New frame menu of the web page (`frame-presets`), which the editor root does not have, so the presets are
//! reached through the palette alone (a known-gap test fails when a menu is added); the inline text editor and Control and K in it
//! (`text_field.rs`); a Mac (`keys.rs`, `overlays.rs`). Two answers differ from the web page's and are pinned as they are: Control
//! and K in a field of the Properties panel opens the palette (the web page leaves the key to the field), and over an open weight
//! menu it opens the palette over the menu (the web page does nothing).

use meldframe_app::{Action, Overlay, Tool};
use rune::{Key, KeyEvent, Mods, PhysicalKeyCode};
use serde_json::Value;

#[allow(dead_code)]
mod common;
use common::design::*;
use common::parity::*;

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

/// Open the palette with Control and K and let its entry animation finish, as the focus goes into the field only then.
fn open(rt: &mut Rt) {
    ctrl_k(rt);
    for _ in 0..30 {
        rt.frame(1.0 / 60.0);
    }
    assert_eq!(overlay(rt), Some(Overlay::Palette), "the palette is open");
}

fn overlay(rt: &Rt) -> Option<Overlay> {
    rt.state.app().state().overlay
}

fn tool(rt: &Rt) -> Tool {
    rt.state.app().state().tool
}

fn type_text(rt: &mut Rt, text: &str) {
    for ch in text.chars() {
        press(rt, Key::Text(ch.to_string()));
    }
}

/// The ids of the rows of the palette, top to bottom.
fn rows(rt: &Rt) -> Vec<String> {
    let mut rows: Vec<_> = rt
        .elements()
        .into_iter()
        .filter(|e| e.role == "option" && !e.exiting)
        .collect();
    rows.sort_by(|a, b| a.rect[1].total_cmp(&b.rect[1]));
    rows.into_iter()
        .filter_map(|e| e.key)
        .map(|k| k.trim_start_matches("option-").to_owned())
        .collect()
}

/// The row the search field names as its active descendant: the one drawn highlighted.
fn highlighted(rt: &Rt) -> Option<String> {
    fn walk(v: &Value, found: &mut Option<String>) {
        if let Some(a) = v.get("active_descendant").or(v.get("activeDescendant")) {
            *found = a
                .as_str()
                .map(|s| s.trim_start_matches("option-").to_owned());
        }
        match v {
            Value::Object(o) => o.values().for_each(|c| walk(c, found)),
            Value::Array(a) => a.iter().for_each(|c| walk(c, found)),
            _ => {}
        }
    }
    let mut found = None;
    walk(&rt.accessibility_json(), &mut found);
    found
}

/// Every text drawn under the element keyed `key`.
fn texts_under(rt: &Rt, key: &str) -> Vec<String> {
    let root = must(rt, key).path;
    rt.elements()
        .into_iter()
        .filter(|e| e.path.starts_with(&format!("{root}/")))
        .filter_map(|e| e.text)
        .collect()
}

fn all_texts(rt: &Rt) -> Vec<String> {
    rt.elements().into_iter().filter_map(|e| e.text).collect()
}

/// The newest node of the file that was not there before.
fn made_since(rt: &Rt, before: &[String]) -> Vec<meldframe_protocol::Node> {
    rt.state
        .app()
        .nodes()
        .iter()
        .filter(|n| !before.contains(&n.id))
        .cloned()
        .collect()
}

fn ids(rt: &Rt) -> Vec<String> {
    rt.state
        .app()
        .nodes()
        .iter()
        .map(|n| n.id.clone())
        .collect()
}

#[test]
fn the_palette_lists_what_the_app_layer_lists_with_the_size_of_each_preset_and_the_key_of_each_entry()
 {
    let mut rt = window(&[]);
    open(&mut rt);
    let entries = rt.state.app().palette("", false);
    assert_eq!(
        rows(&rt),
        entries.iter().map(|e| e.id.clone()).collect::<Vec<_>>(),
        "every entry of the app layer is a row, in its order"
    );
    for size in [
        "1440 \u{d7} 900",
        "1920 \u{d7} 1080",
        "768 \u{d7} 1024",
        "390 \u{d7} 844",
        "375 \u{d7} 667",
        "595 \u{d7} 842",
        "612 \u{d7} 792",
    ] {
        assert!(
            all_texts(&rt).iter().any(|t| t == size),
            "the preset of {size} shows its size"
        );
    }
    for id in ["undo", "tool-text", "zoom-in"] {
        let key = entries
            .iter()
            .find(|e| e.id == id)
            .and_then(|e| e.shortcut.clone())
            .unwrap_or_else(|| panic!("{id} has a key in the app layer"));
        assert!(
            texts_under(&rt, &format!("option-{id}")).contains(&key),
            "{id} shows {key}"
        );
    }
    // Redo and Delete are listed and say they cannot run: nothing was undone and nothing is selected.
    for id in ["redo", "delete"] {
        assert!(!entries.iter().find(|e| e.id == id).unwrap().enabled);
    }
}

#[test]
fn typing_narrows_the_list_best_match_first_with_its_count_and_no_match_keeps_the_palette_open() {
    let mut rt = window(&[]);
    open(&mut rt);
    type_text(&mut rt, "frame");
    let listed = rows(&rt);
    assert_eq!(
        listed[0], "tool-frame",
        "the best match is first: {listed:?}"
    );
    assert!(listed.contains(&"preset-a4".to_owned()) && !listed.contains(&"undo".to_owned()));
    assert_eq!(highlighted(&rt).as_deref(), Some("tool-frame"));
    assert!(
        all_texts(&rt).contains(&meldframe_app::palette::results_text(listed.len())),
        "the count of the list is written under it"
    );
    type_text(&mut rt, "xyzzy");
    assert!(rows(&rt).is_empty() && highlighted(&rt).is_none());
    assert!(all_texts(&rt).contains(&"Nothing matches.".to_owned()));
    press(&mut rt, Key::Enter);
    assert_eq!(
        overlay(&rt),
        Some(Overlay::Palette),
        "Enter has nothing to run"
    );
    assert_eq!(tool(&rt), Tool::Select);
}

#[test]
fn enter_runs_the_match_and_escape_gives_the_focus_back_to_the_tool_button_that_had_it() {
    let mut rt = window(&[]);
    tab_to(&mut rt, "tool-text");
    open(&mut rt);
    assert_eq!(focused(&rt).as_deref(), Some("input"));
    press(&mut rt, Key::Escape);
    assert_eq!(overlay(&rt), None);
    assert_eq!(
        focused(&rt).as_deref(),
        Some("tool-text"),
        "Escape gives it back"
    );
    open(&mut rt);
    type_text(&mut rt, "rectangle");
    press(&mut rt, Key::Enter);
    assert_eq!(overlay(&rt), None);
    assert_eq!(tool(&rt), Tool::Rectangle, "Enter ran the Rectangle tool");
    assert_eq!(
        focused(&rt).as_deref(),
        Some("tool-text"),
        "and the focus is back"
    );
    // Control and K again closes it, and typed tool letters are text and choose no tool.
    open(&mut rt);
    type_text(&mut rt, "vrt");
    assert_eq!(
        tool(&rt),
        Tool::Rectangle,
        "typing in the palette changed no tool"
    );
    ctrl_k(&mut rt);
    assert_eq!(overlay(&rt), None, "Control and K closes it");
}

#[test]
fn the_arrows_skip_an_entry_that_cannot_run_and_enter_on_one_does_nothing() {
    let mut rt = window(&["r1"]);
    // One edit, so that Undo can run and Redo cannot.
    act(
        &mut rt,
        vec![Action::Move {
            id: "r1".into(),
            x: 40.0,
            y: 40.0,
        }],
    );
    open(&mut rt);
    type_text(&mut rt, "do");
    let entries = rt.state.app().palette("do", false);
    let flags: Vec<(String, bool)> = entries.iter().map(|e| (e.id.clone(), e.enabled)).collect();
    assert_eq!(
        flags,
        [("undo".to_owned(), true), ("redo".to_owned(), false)],
        "Undo can run, Redo is listed and cannot"
    );
    assert_eq!(rows(&rt), ["undo", "redo"]);
    assert_eq!(highlighted(&rt).as_deref(), Some("undo"));
    press(&mut rt, Key::Down);
    assert_eq!(
        highlighted(&rt).as_deref(),
        Some("undo"),
        "Down skips the entry that cannot run and wraps to the one that can"
    );
    for _ in 0..2 {
        press(&mut rt, Key::Backspace);
    }
    type_text(&mut rt, "redo");
    assert_eq!(highlighted(&rt), None);
    press(&mut rt, Key::Enter);
    assert_eq!(
        overlay(&rt),
        Some(Overlay::Palette),
        "Enter on Redo does nothing"
    );
}

#[test]
fn each_preset_makes_a_frame_of_its_size_and_a_press_on_a_row_runs_it() {
    let presets = [
        ("desktop", "desktop", 1440.0, 900.0),
        ("desktopHd", "desktop hd", 1920.0, 1080.0),
        ("tablet", "tablet", 768.0, 1024.0),
        ("mobile", "mobile", 390.0, 844.0),
        ("phoneSmall", "phone small", 375.0, 667.0),
        ("a4", "a4", 595.0, 842.0),
        ("letter", "letter", 612.0, 792.0),
    ];
    let mut rt = window(&[]);
    for (id, query, w, h) in presets {
        let before = ids(&rt);
        open(&mut rt);
        // A query brings the row into the visible part of the list, which a press needs: the list scrolls.
        type_text(&mut rt, &format!("new frame {query}"));
        click(&mut rt, &format!("option-preset-{id}"));
        let made = made_since(&rt, &before);
        assert_eq!(made.len(), 1, "{id}: one frame");
        assert_eq!((made[0].w, made[0].h), (w, h), "{id}");
        assert_eq!(overlay(&rt), None, "{id}: the palette closed");
    }
    // The same by the keyboard, as the web script does it: a query and Enter.
    let before = ids(&rt);
    open(&mut rt);
    type_text(&mut rt, "new letter");
    press(&mut rt, Key::Enter);
    let made = made_since(&rt, &before);
    assert_eq!(made.len(), 1);
    assert_eq!(
        (made[0].w, made[0].h),
        (612.0, 792.0),
        "the keyboard made a Letter frame"
    );
}

#[test]
fn delete_and_undo_and_zoom_in_run_from_the_palette() {
    let mut rt = window(&["r2"]);
    let zoom = rt.state.app().state().camera.zoom;
    open(&mut rt);
    type_text(&mut rt, "zoom in");
    click(&mut rt, "option-zoom-in");
    assert!(
        rt.state.app().state().camera.zoom > zoom,
        "a press on Zoom in ran it"
    );
    open(&mut rt);
    type_text(&mut rt, "delete");
    press(&mut rt, Key::Enter);
    assert!(
        !ids(&rt).contains(&"r2".to_owned()),
        "the palette ran Delete on the selection"
    );
    open(&mut rt);
    type_text(&mut rt, "undo");
    press(&mut rt, Key::Enter);
    assert!(
        ids(&rt).contains(&"r2".to_owned()),
        "and Undo brought it back"
    );
}

#[test]
fn control_and_k_over_the_export_dialog_does_nothing_and_the_dialog_keeps_the_focus() {
    let mut rt = window_tall(&["root"]);
    click(&mut rt, "export-html");
    assert!(rt.state.app().state().export.dialog.is_some());
    ctrl_k(&mut rt);
    assert_eq!(
        overlay(&rt),
        None,
        "the palette did not open over the dialog"
    );
    assert!(element(&rt, "palette").is_none());
    assert!(element(&rt, "export-dialog").is_some(), "the dialog stays");
    press(&mut rt, Key::Escape);
    assert!(rt.state.app().state().export.dialog.is_none());
    assert_eq!(
        focused(&rt).as_deref(),
        Some("export-html"),
        "Escape gives the focus back"
    );
}

/// The web page does not open the palette from a field of the inspector (the key is the field's); the Rune shell does, on purpose
/// (E8.3.10: Control or Command and K is not the field's, it reaches the window, and the blur of the field commits its draft, as
/// `text_field.rs` holds for the text of a node). Letters typed in the field before are text and choose no tool, as on the web.
#[test]
fn control_and_k_in_a_field_of_the_properties_panel_opens_the_palette_and_the_blur_commits_the_draft()
 {
    let mut rt = window(&["r1"]);
    enter(&mut rt, "prop-name", "vf");
    assert_eq!(shown(&rt, "prop-name"), "vf");
    assert_eq!(
        tool(&rt),
        Tool::Select,
        "tool letters typed in a field are text"
    );
    assert!(
        ops(&rt).is_empty(),
        "nothing is committed while the field has the focus"
    );
    ctrl_k(&mut rt);
    for _ in 0..30 {
        rt.frame(1.0 / 60.0);
    }
    assert_eq!(
        overlay(&rt),
        Some(Overlay::Palette),
        "differs from the web page, on purpose"
    );
    assert_eq!(
        node(&rt, "r1").map(|n| n.name),
        Some("vf".to_owned()),
        "the blur committed the draft"
    );
    assert_eq!(ops(&rt).len(), 1, "as one op");
    type_text(&mut rt, "vfr");
    assert_eq!(
        tool(&rt),
        Tool::Select,
        "letters typed in the palette are its text"
    );
    assert_eq!(
        node(&rt, "r1").map(|n| n.name),
        Some("vf".to_owned()),
        "and not the field's"
    );
}

/// Over an open menu the web page does nothing: the menu stays and no second overlay opens (`palette-e2e.mjs`; the page does not send
/// Control and K while a menu is open, and still calls `preventDefault`). The weight menu of a text is the kit's popup, which the app
/// layer does not know (a menu's open state is the component library's), so the shell asks where the focus is and does not send the
/// key while the focus is in a menu (`keys::menu_open`); the key is consumed all the same.
#[test]
fn control_and_k_over_the_open_weight_menu_does_nothing_and_the_menu_stays_as_it_was() {
    let mut rt = window(&["t1"]);
    click(&mut rt, "prop-fontWeight");
    assert!(element(&rt, "weight-700").is_some(), "the menu is open");
    let on = focused(&rt);
    assert!(on.is_some(), "a row of the menu has the focus");
    ctrl_k(&mut rt);
    for _ in 0..30 {
        rt.frame(1.0 / 60.0);
    }
    assert_eq!(overlay(&rt), None, "the palette did not open over the menu");
    assert!(element(&rt, "weight-700").is_some(), "the menu stayed open");
    assert_eq!(focused(&rt), on, "and its row keeps the focus");
    // The menu still works: an arrow moves its highlight, Escape closes it and gives the focus back to its button.
    press(&mut rt, Key::Escape);
    assert!(
        element(&rt, "weight-700").is_none(),
        "Escape closes the menu"
    );
    assert_eq!(
        focused(&rt).as_deref(),
        Some("prop-fontWeight"),
        "and gives the focus back to its button"
    );
    // With the menu shut the key opens the palette again: nothing was left in a state that refuses it.
    open(&mut rt);
    assert_eq!(overlay(&rt), Some(Overlay::Palette));
}

/// Known gap: the web page's New frame menu (`frame-presets`, rows of the presets with their sizes) is not in the editor root; the
/// presets are the palette's entries only. This fails when a menu is added, and the row of `docs/rune-parity.md` changes with it.
#[test]
fn known_gap_the_editor_root_has_no_new_frame_menu_only_the_palette_makes_presets() {
    let rt = window(&[]);
    assert!(
        rt.elements().iter().all(|e| e
            .key
            .as_deref()
            .is_none_or(|k| k != "frame-presets" && k != "file-menu")),
        "a New frame or File menu exists now: ask its rows as palette-e2e does"
    );
}
