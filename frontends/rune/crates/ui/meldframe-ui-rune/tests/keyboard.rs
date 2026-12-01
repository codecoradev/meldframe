//! The live states and the keyboard of the controls (E8.3.1), through a headless runtime: the pointer over a control and held
//! down, Tab order and focus, Return and Space on a button and on a switch, and what a field reports (nothing for a keystroke; a
//! commit on Return and on leaving it; a cancel on Escape). No composition is exercised: the input method is E8.3.8's.

use meldframe_ui_rune::bound::Theme;
use meldframe_ui_rune::gallery::{Gallery, Kind, Six, runtime};
use rune::{Key, KeyEvent, Mods, Runtime};

fn strip() -> Runtime<Gallery> {
    runtime(Gallery::new(Kind::Strip, Six::Default, Theme::Dark))
}

fn press(rt: &mut Runtime<Gallery>, key: Key) {
    rt.key(KeyEvent {
        key,
        mods: Mods::default(),
    });
    rt.frame(0.0);
}

fn tab(rt: &mut Runtime<Gallery>) {
    press(rt, Key::Tab);
}

fn space(rt: &mut Runtime<Gallery>) {
    press(rt, Key::Text(" ".into()));
}

fn focused(rt: &Runtime<Gallery>) -> Option<String> {
    rt.elements()
        .into_iter()
        .find(|e| e.focused)
        .and_then(|e| e.key)
}

#[test]
fn tab_visits_the_enabled_controls_in_the_order_of_the_tree_and_skips_the_disabled_one() {
    let mut rt = strip();
    let mut order = Vec::new();
    for _ in 0..4 {
        tab(&mut rt);
        order.push(focused(&rt));
    }
    // The button, then the switch (its row), then the field's editor, then the last button; the disabled one is not visited.
    let keys: Vec<_> = order.iter().map(|k| k.as_deref().unwrap_or("-")).collect();
    assert_eq!(keys, ["first", "switch", "input", "last"], "{keys:?}");
    assert!(
        rt.elements()
            .iter()
            .find(|e| e.key.as_deref() == Some("off"))
            .is_some_and(|e| !e.focusable && !e.inert)
    );
}

#[test]
fn tab_focuses_a_button_with_the_ring() {
    let mut rt = strip();
    tab(&mut rt);
    let first = |rt: &Runtime<Gallery>| {
        rt.elements()
            .into_iter()
            .find(|e| e.key.as_deref() == Some("first"))
            .unwrap()
    };
    assert!(
        first(&rt).focused && first(&rt).focus_visible,
        "Tab focuses it with the ring"
    );
}

#[test]
fn space_and_return_both_press_a_button() {
    for key in [Key::Text(" ".into()), Key::Enter] {
        let mut rt = strip();
        tab(&mut rt);
        press(&mut rt, key);
        assert_eq!(rt.state.log, ["press:first"]);
    }
}

#[test]
fn a_disabled_button_does_nothing_under_the_pointer_or_the_keyboard() {
    let mut rt = strip();
    let (x, y) = rt.find("off").expect("the disabled button");
    rt.pointer_down(x, y);
    rt.pointer_up(x, y);
    rt.frame(0.0);
    for _ in 0..8 {
        tab(&mut rt);
        space(&mut rt);
        press(&mut rt, Key::Enter);
    }
    assert!(
        !rt.state.log.iter().any(|l| l == "press:off"),
        "{:?}",
        rt.state.log
    );
}

#[test]
fn a_switch_toggles_with_space_and_with_a_press_and_not_with_return() {
    let mut rt = strip();
    tab(&mut rt);
    tab(&mut rt);
    assert_eq!(focused(&rt).as_deref(), Some("switch"));
    press(&mut rt, Key::Enter);
    assert!(
        rt.state.log.is_empty() && !rt.state.on,
        "Return does not toggle a switch"
    );
    space(&mut rt);
    assert_eq!(rt.state.log, ["toggle"]);
    assert!(rt.state.on);
    let (x, y) = rt.find("switch").expect("the switch");
    rt.pointer_down(x, y);
    rt.pointer_up(x, y);
    rt.frame(0.0);
    assert_eq!(rt.state.log, ["toggle", "toggle"]);
    assert!(!rt.state.on);
}

#[test]
fn the_pointer_over_a_control_and_held_down_drives_hover_and_press() {
    let mut rt = strip();
    let (x, y) = rt.find("first").expect("the button");
    let first = |rt: &Runtime<Gallery>| {
        rt.elements()
            .into_iter()
            .find(|e| e.key.as_deref() == Some("first"))
            .unwrap()
    };
    assert_eq!((first(&rt).hover, first(&rt).press), (0.0, 0.0));
    rt.pointer_move(x, y);
    for _ in 0..30 {
        rt.frame(1.0 / 60.0);
    }
    assert!(first(&rt).hover > 0.9, "hover {}", first(&rt).hover);
    rt.pointer_down(x, y);
    for _ in 0..30 {
        rt.frame(1.0 / 60.0);
    }
    assert!(first(&rt).press > 0.9, "press {}", first(&rt).press);
    rt.pointer_up(x, y);
    rt.frame(0.0);
    assert_eq!(rt.state.log, ["press:first"]);
}

fn into_field(rt: &mut Runtime<Gallery>) {
    for _ in 0..3 {
        tab(rt);
    }
    assert_eq!(focused(rt).as_deref(), Some("input"));
}

#[test]
fn a_keystroke_in_a_field_is_the_fields_own_and_a_commit_is_reported_on_return() {
    let mut rt = strip();
    into_field(&mut rt);
    press(&mut rt, Key::Text("5".into()));
    assert_eq!(
        rt.state.edit.text, "2405",
        "Rune writes the keystroke into the shell's edit"
    );
    assert!(
        rt.state.log.is_empty(),
        "nothing is reported for a keystroke: {:?}",
        rt.state.log
    );
    press(&mut rt, Key::Enter);
    assert_eq!(rt.state.log, ["commit:2405"]);
}

#[test]
fn leaving_a_field_commits_and_escape_cancels() {
    let mut rt = strip();
    into_field(&mut rt);
    press(&mut rt, Key::Text("7".into()));
    tab(&mut rt);
    assert_eq!(rt.state.log, ["commit:2407"], "leaving the field commits");
    let mut rt = strip();
    into_field(&mut rt);
    press(&mut rt, Key::Escape);
    assert_eq!(rt.state.log, ["cancel"]);
}

#[test]
fn the_error_of_a_field_is_its_description_and_a_live_region_and_the_field_is_invalid() {
    let rt = runtime(Gallery::new(Kind::FieldError, Six::Default, Theme::Dark));
    let tree = rt.accessibility_json().to_string();
    assert!(tree.contains("Enter a number from 1 to 4096"), "{tree}");
    assert!(tree.contains("live-assertive"), "{tree}");
    assert!(tree.contains("invalid"), "{tree}");
    let ok = runtime(Gallery::new(Kind::Field, Six::Default, Theme::Dark))
        .accessibility_json()
        .to_string();
    assert!(
        !ok.contains("live-assertive") && !ok.contains("invalid"),
        "{ok}"
    );
}
