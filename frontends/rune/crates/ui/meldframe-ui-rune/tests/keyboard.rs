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

// The contract of a field (`controls::Field`): a commit is reported when Return is pressed or the field is left and the text in
// the edit is not the text the app layer shows; Escape puts the app layer's text back, reports a cancel and leaves nothing to
// commit. So an edit is committed once, a cancel is never followed by a commit, and passing through an untouched field commits
// nothing. The field keeps no state of its own: the app layer answering the commit is what makes the second one unnecessary.

#[test]
fn return_and_then_leaving_the_field_commit_once() {
    let mut rt = strip();
    into_field(&mut rt);
    press(&mut rt, Key::Text("5".into()));
    press(&mut rt, Key::Enter);
    tab(&mut rt);
    assert_eq!(rt.state.log, ["commit:2405"]);
}

#[test]
fn leaving_an_edited_field_commits_once_and_the_edit_is_not_committed_again_after_a_return_to_it() {
    let mut rt = strip();
    into_field(&mut rt);
    press(&mut rt, Key::Text("7".into()));
    tab(&mut rt);
    assert_eq!(rt.state.log, ["commit:2407"], "leaving the field commits");
    // Round to the field again (the last button, the first, the switch, the field) and out: nothing more is committed.
    for _ in 0..3 {
        tab(&mut rt);
    }
    assert_eq!(focused(&rt).as_deref(), Some("input"));
    tab(&mut rt);
    assert_eq!(rt.state.log, ["commit:2407"]);
}

#[test]
fn escape_puts_the_text_back_reports_a_cancel_and_leaving_afterwards_commits_nothing() {
    let mut rt = strip();
    into_field(&mut rt);
    press(&mut rt, Key::Text("7".into()));
    press(&mut rt, Key::Escape);
    assert_eq!(rt.state.edit.text, "240", "the app layer's text is back");
    assert_eq!(rt.state.log, ["cancel"]);
    tab(&mut rt);
    assert_eq!(
        rt.state.log,
        ["cancel"],
        "a cancel is not followed by a commit"
    );
}

#[test]
fn passing_through_an_untouched_field_and_pressing_return_in_it_commit_nothing() {
    let mut rt = strip();
    into_field(&mut rt);
    press(&mut rt, Key::Enter);
    tab(&mut rt);
    assert!(rt.state.log.is_empty(), "{:?}", rt.state.log);
}

#[test]
fn a_text_the_app_layer_refused_is_committed_again_on_leaving_because_the_edit_still_differs() {
    let mut rt = strip();
    rt.state.refuse = true;
    into_field(&mut rt);
    press(&mut rt, Key::Text("5".into()));
    press(&mut rt, Key::Enter);
    tab(&mut rt);
    assert_eq!(rt.state.log, ["commit:2405", "commit:2405"]);
}

#[test]
fn return_and_space_press_an_icon_button_too() {
    for key in [Key::Text(" ".into()), Key::Enter] {
        let mut rt = runtime(Gallery::new(Kind::Icon, Six::Default, Theme::Dark));
        tab(&mut rt);
        assert_eq!(focused(&rt).as_deref(), Some("subject"));
        press(&mut rt, key);
        assert_eq!(rt.state.log, ["press:subject"]);
    }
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
