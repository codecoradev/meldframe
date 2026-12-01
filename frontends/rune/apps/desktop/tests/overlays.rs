//! The command palette and the shortcut sheet in the native shell (E8.3.10), through Rune's headless runtime with real key events
//! and pointer presses: Control or Command and K opens and closes the palette, typing is the field's, the arrows and Enter run an
//! entry, Escape closes, `?` opens and closes the sheet, an entry can open the sheet, a new frame is centred on the middle of the
//! view, and the focus goes in and goes back to where it was. Both platforms are driven, Command in place of Control on a Mac.
//! Headless on Linux: no macOS window, no native keyboard and no screen reader were used.

use meldframe_app::{Action, AppState, Overlay, Tool};
use meldframe_camera::visible_world_rect;
use meldframe_desktop::State;
use meldframe_desktop::tree::tree_text;
use meldframe_protocol::Node;
use rune::{Key, KeyEvent, Mods, PhysicalKeyCode, Runtime};
use serde_json::json;

#[allow(dead_code)]
mod common;
use common::rig;

fn nodes() -> Vec<Node> {
    serde_json::from_value(json!([
        {"id": "f1", "type": "frame", "x": 0, "y": 0, "w": 400, "h": 300},
        {"id": "r1", "type": "rect", "parentId": "f1", "x": 20, "y": 20, "w": 50, "h": 40}
    ]))
    .expect("the nodes parse")
}

fn on_a_mac() -> State {
    let mut s = State::with_nodes(nodes(), true);
    s.set_mac(true);
    s
}

fn elsewhere() -> State {
    let mut s = State::with_nodes(nodes(), true);
    s.set_mac(false);
    s
}

fn window(mac: bool) -> Runtime<State> {
    rig::runtime(if mac { on_a_mac } else { elsewhere })
}

/// A window with a rectangle selected, so that the Move button of the bar can take the focus: the opener of a palette.
fn with_a_control(mac: bool) -> Runtime<State> {
    let mut rt = window(mac);
    rig::act(
        &mut rt,
        vec![Action::Select {
            ids: vec!["r1".to_owned()],
        }],
    );
    rt
}

fn frames(rt: &mut Runtime<State>, n: usize) {
    for _ in 0..n {
        rt.frame(1.0 / 60.0);
    }
}

/// The platform's command modifier: Command on a Mac (with `logo`), Control elsewhere.
fn command(mac: bool) -> Mods {
    Mods {
        cmd: true,
        ctrl: !mac,
        logo: mac,
        ..Mods::default()
    }
}

fn press(rt: &mut Runtime<State>, key: Key, mods: Mods, code: Option<PhysicalKeyCode>) {
    let event = KeyEvent { key, mods };
    match code {
        Some(code) => rt.key_with(event, code, None),
        None => rt.key(event),
    }
    frames(rt, 2);
}

fn plain(rt: &mut Runtime<State>, key: Key) {
    press(rt, key, Mods::default(), None);
}

fn command_k(rt: &mut Runtime<State>, mac: bool) {
    press(
        rt,
        Key::Command('k'),
        command(mac),
        Some(PhysicalKeyCode::KeyK),
    );
}

fn question_mark(rt: &mut Runtime<State>) {
    let shift = Mods {
        shift: true,
        ..Mods::default()
    };
    press(
        rt,
        Key::Text("?".into()),
        shift,
        Some(PhysicalKeyCode::Slash),
    );
}

fn type_text(rt: &mut Runtime<State>, text: &str) {
    for ch in text.chars() {
        plain(rt, Key::Text(ch.to_string()));
    }
}

fn overlay(rt: &Runtime<State>) -> Option<Overlay> {
    rig::app(rt).state().overlay
}

fn focused(rt: &Runtime<State>) -> Option<String> {
    rt.elements()
        .into_iter()
        .find(|e| e.focused)
        .and_then(|e| e.key)
}

fn exists(rt: &Runtime<State>, key: &str) -> bool {
    rt.elements()
        .iter()
        .any(|e| e.key.as_deref() == Some(key) && !e.exiting)
}

fn texts(rt: &Runtime<State>) -> Vec<String> {
    rt.elements().into_iter().filter_map(|e| e.text).collect()
}

/// The ids of the rows of the palette, top to bottom.
fn rows(rt: &Runtime<State>) -> Vec<String> {
    let mut rows: Vec<_> = rt
        .elements()
        .into_iter()
        .filter(|e| e.role == "option")
        .collect();
    rows.sort_by(|a, b| a.rect[1].total_cmp(&b.rect[1]));
    rows.into_iter()
        .filter_map(|e| e.key)
        .map(|k| k.trim_start_matches("option-").to_owned())
        .collect()
}

fn tool(rt: &Runtime<State>) -> Tool {
    rig::app(rt).state().tool
}

#[test]
fn control_or_command_and_k_opens_the_palette_with_the_focus_in_its_field_and_again_closes_it() {
    for mac in [false, true] {
        let mut rt = window(mac);
        assert!(!exists(&rt, "palette"));
        command_k(&mut rt, mac);
        assert_eq!(overlay(&rt), Some(Overlay::Palette), "mac={mac}");
        assert!(exists(&rt, "palette"));
        assert_eq!(
            focused(&rt).as_deref(),
            Some("input"),
            "the field has the focus"
        );
        let want: Vec<String> = rig::app(&rt)
            .palette("", mac)
            .into_iter()
            .map(|e| e.id)
            .collect();
        assert_eq!(rows(&rt), want, "the rows are the app layer's entries");
        let shown = texts(&rt).join("|");
        if mac {
            assert!(
                shown.contains('\u{2318}') && !shown.contains("Ctrl+Z"),
                "{shown}"
            );
        } else {
            assert!(
                shown.contains("Ctrl+Z") && !shown.contains('\u{2318}'),
                "{shown}"
            );
        }
        command_k(&mut rt, mac);
        assert_eq!(overlay(&rt), None, "the same key closes it, mac={mac}");
        assert!(!exists(&rt, "palette"));
    }
}

#[test]
fn typing_is_text_it_narrows_the_list_and_runs_no_tool_key() {
    // Proves that the keys R and E and a `?` pressed in the field are text for the field: they narrow the list, make no tool, open
    // no sheet and tell the app layer nothing. It does not prove the app layer's own rule that a field owns every key
    // (`KeyFocus::TextField`, `owned` in `keys/decide.rs` of the app layer, covered by the app layer's own tests in
    // `crates/app/meldframe-app/tests/key_input.rs`): the field takes these keys before the window hears them, so that rule is not
    // reached from here.
    let mut rt = window(false);
    command_k(&mut rt, false);
    let before: AppState = rig::app(&rt).state().clone();
    let sent = rt.state.outbox().len();
    let ids = |rt: &Runtime<State>, query: &str| -> Vec<String> {
        rig::app(rt)
            .palette(query, false)
            .into_iter()
            .map(|e| e.id)
            .collect()
    };
    let all = ids(&rt, "");
    // First the letters of two tool keys (R is the Rectangle tool, E the Ellipse): the list narrows to what the app layer gives for
    // them, and not to nothing, so that a field that swallowed them (a list that stays whole) or a key table that took them (a tool
    // chosen) fails here.
    type_text(&mut rt, "re");
    let narrowed = ids(&rt, "re");
    assert!(
        !narrowed.is_empty() && narrowed.len() < all.len(),
        "\"re\" keeps some entries and drops others: {narrowed:?}"
    );
    assert_eq!(rows(&rt), narrowed, "the field took R and E as text");
    assert_eq!(
        tool(&rt),
        before.tool,
        "R and E typed in the field are not tool keys"
    );
    // Then `?`, which opens the sheet from the page: with the Shift and the physical Slash a real press has, it is text here.
    question_mark(&mut rt);
    assert_eq!(
        overlay(&rt),
        Some(Overlay::Palette),
        "`?` typed in the field does not open the sheet"
    );
    assert!(!exists(&rt, "sheet"), "and no sheet is drawn");
    assert!(exists(&rt, "palette"), "and the palette is still drawn");
    assert_eq!(
        rows(&rt),
        ids(&rt, "re?"),
        "the field took `?` as text: the list is the app layer's for the query with it"
    );
    assert_ne!(
        rows(&rt),
        narrowed,
        "(and the `?` changed the list, so it did reach the field)"
    );
    assert!(
        rig::app(&rt).state() == &before,
        "the app layer was told nothing"
    );
    assert_eq!(
        rt.state.outbox().len(),
        sent,
        "and nothing was asked of the transport"
    );
}

#[test]
fn enter_runs_the_highlighted_entry_and_the_next_opening_starts_empty() {
    let mut rt = window(false);
    command_k(&mut rt, false);
    type_text(&mut rt, "rect");
    plain(&mut rt, Key::Enter);
    assert_eq!(tool(&rt), Tool::Rectangle);
    assert_eq!(overlay(&rt), None);
    assert!(!exists(&rt, "palette"));
    // The card has faded out when it is opened again.
    frames(&mut rt, 30);
    command_k(&mut rt, false);
    let all: Vec<String> = rig::app(&rt)
        .palette("", false)
        .into_iter()
        .map(|e| e.id)
        .collect();
    assert_eq!(rows(&rt), all, "the query of the last opening is gone");
}

#[test]
fn the_arrows_move_the_highlight_and_enter_runs_that_row() {
    let mut rt = window(false);
    command_k(&mut rt, false);
    plain(&mut rt, Key::Down);
    plain(&mut rt, Key::Down);
    plain(&mut rt, Key::Enter);
    assert_eq!(
        tool(&rt),
        Tool::Rectangle,
        "the third entry is the Rectangle tool"
    );
}

#[test]
fn escape_closes_the_palette_and_the_focus_goes_back_to_the_control_that_had_it() {
    for mac in [false, true] {
        let mut rt = with_a_control(mac);
        plain(&mut rt, Key::Tab);
        let opener = focused(&rt).expect("Tab focuses a control of the bar");
        command_k(&mut rt, mac);
        assert_eq!(focused(&rt).as_deref(), Some("input"));
        plain(&mut rt, Key::Escape);
        assert_eq!(overlay(&rt), None);
        assert_eq!(focused(&rt), Some(opener), "mac={mac}");
    }
}

#[test]
fn the_question_mark_opens_the_sheet_and_closes_it_and_escape_does_too() {
    for mac in [false, true] {
        let mut rt = window(mac);
        question_mark(&mut rt);
        assert_eq!(overlay(&rt), Some(Overlay::Help), "mac={mac}");
        assert!(exists(&rt, "sheet"));
        let sheet = meldframe_app::keys::sheet::sheet(mac, rig::app(&rt).layout_on_canvas());
        let shown = texts(&rt);
        for g in &sheet {
            for r in &g.rows {
                assert!(shown.contains(&r.name.to_owned()), "row {}", r.name);
                for key in &r.keys {
                    assert!(shown.contains(key), "key {key} of {}", r.name);
                }
            }
        }
        let keys = shown.join("|");
        assert_eq!(
            keys.contains('\u{2318}'),
            mac,
            "Command is written on a Mac and Control elsewhere"
        );
        question_mark(&mut rt);
        assert_eq!(overlay(&rt), None, "? closes the sheet");
        question_mark(&mut rt);
        assert!(exists(&rt, "sheet"));
        plain(&mut rt, Key::Escape);
        assert_eq!(overlay(&rt), None, "Escape closes it");
        assert!(!exists(&rt, "sheet"));
    }
}

#[test]
fn a_palette_entry_that_opens_the_sheet_ends_with_the_focus_where_the_palette_was_opened_from() {
    let mut rt = with_a_control(false);
    plain(&mut rt, Key::Tab);
    let opener = focused(&rt).expect("a control has the focus");
    command_k(&mut rt, false);
    type_text(&mut rt, "shortcuts");
    plain(&mut rt, Key::Enter);
    assert_eq!(overlay(&rt), Some(Overlay::Help));
    assert!(exists(&rt, "sheet") && !exists(&rt, "palette"));
    assert_eq!(focused(&rt).as_deref(), Some("sheet-close"));
    plain(&mut rt, Key::Escape);
    assert_eq!(overlay(&rt), None);
    assert_eq!(focused(&rt), Some(opener));
}

#[test]
fn a_new_frame_from_the_palette_is_centred_on_the_middle_of_the_view() {
    let mut rt = window(false);
    let before: Vec<String> = rig::app(&rt).nodes().iter().map(|n| n.id.clone()).collect();
    command_k(&mut rt, false);
    type_text(&mut rt, "new frame desktop");
    plain(&mut rt, Key::Enter);
    let app = rig::app(&rt);
    let made: Vec<&Node> = app
        .nodes()
        .iter()
        .filter(|n| !before.contains(&n.id))
        .collect();
    assert_eq!(made.len(), 1, "one frame was made");
    let s = app.state();
    let view = visible_world_rect(&s.camera, s.viewport);
    let (cx, cy) = (view.x + view.w / 2.0, view.y + view.h / 2.0);
    let n = made[0];
    assert_eq!((n.w, n.h), (1440.0, 900.0), "the Desktop preset");
    assert!(
        (n.x + n.w / 2.0 - cx).abs() <= 1.0 && (n.y + n.h / 2.0 - cy).abs() <= 1.0,
        "centred on ({cx}, {cy}), at ({}, {})",
        n.x,
        n.y
    );
    assert!(
        !rt.state.outbox().is_empty(),
        "the op is asked of the transport"
    );
}

#[test]
fn a_press_on_a_row_runs_it_and_a_press_on_the_scrim_closes_the_palette() {
    let mut rt = window(false);
    command_k(&mut rt, false);
    frames(&mut rt, 30);
    let (x, y) = rt.find("option-tool-ellipse").expect("the row");
    rt.pointer_down(x, y);
    rt.pointer_up(x, y);
    frames(&mut rt, 2);
    assert_eq!(tool(&rt), Tool::Ellipse);
    assert_eq!(overlay(&rt), None);
    command_k(&mut rt, false);
    frames(&mut rt, 30);
    let at = rt
        .elements()
        .into_iter()
        .find(|e| e.key.as_deref() == Some("palette-scrim"))
        .expect("the scrim")
        .rect;
    rt.pointer_down(at[0] + 3.0, at[1] + at[3] - 3.0);
    rt.pointer_up(at[0] + 3.0, at[1] + at[3] - 3.0);
    frames(&mut rt, 2);
    assert_eq!(overlay(&rt), None, "a press outside the card closes it");
    assert_eq!(tool(&rt), Tool::Ellipse, "and runs nothing");
}

#[test]
fn the_shell_with_the_palette_open_and_with_the_sheet_open_are_goldens() {
    let mut rt = window(false);
    command_k(&mut rt, false);
    type_text(&mut rt, "zoom");
    common::golden("tree_palette.json", tree_text(&rt).as_bytes());
    plain(&mut rt, Key::Escape);
    question_mark(&mut rt);
    common::golden("tree_sheet.json", tree_text(&rt).as_bytes());
    // Closed again and faded out, the shell is the one a fresh window draws: an overlay leaves nothing behind in the tree.
    plain(&mut rt, Key::Escape);
    frames(&mut rt, 30);
    assert_eq!(overlay(&rt), None);
    assert!(
        tree_text(&rt) == tree_text(&window(false)),
        "the shell after the palette and the sheet were opened and closed is the shell of a fresh window"
    );
}
