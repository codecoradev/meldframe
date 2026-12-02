//! The mode switch of the Variables panel on the data of the real app layer: only a collection with several modes has one, a press or an
//! arrow chooses a mode, the values and the names of the fields follow the app layer, and a field left by the press commits for its own mode.

mod common;

use common::*;
use meldframe_ui_rune::bound::Theme;
use serde_json::json;
use variables_ui_rune::keys;

#[test]
fn only_a_collection_with_more_than_one_mode_has_a_switch_and_the_hint_says_what_it_is_for() {
    let rt = window(Theme::Dark);
    assert!(element(&rt, &keys::collection("var-modes", "c1")).is_some());
    assert!(element(&rt, &keys::collection("var-modes", "c2")).is_none());
    assert_eq!(
        a11y(&rt, &keys::collection("var-modes", "c1"))["name"],
        "Mode of appearance"
    );
    assert_eq!(
        text(&rt, "var-mode-hint").as_deref(),
        Some("Switch mode to edit its values.")
    );
    let rt = window_with(nodes(FILE), Vec::new(), &[], Theme::Dark);
    assert!(
        element(&rt, "var-mode-hint").is_none(),
        "no switch, no hint"
    );
}

#[test]
fn a_mode_is_chosen_with_a_click_or_the_arrows_and_the_values_and_names_follow_the_app_layer() {
    let mut rt = window(Theme::Dark);
    assert!(has_state(&rt, "modes-light", "checked"));
    click(&mut rt, "modes-dark");
    assert_eq!(
        sent_json(&rt),
        [json!({"type": "setMode", "collection": "c1", "mode": "dark"})]
    );
    assert!(has_state(&rt, "modes-dark", "checked") && !has_state(&rt, "modes-light", "checked"));
    // The row shows what the dark mode holds: round is 12, and ink is an alias of bg, drawn as the name of its target.
    assert_eq!(shown(&rt, &keys::value("round", "dark")), "12");
    assert_eq!(shown(&rt, &keys::value("ink", "dark")), "\u{2192} bg");
    assert!(
        element(&rt, &keys::value("round", "light")).is_none(),
        "the field of another mode is gone"
    );
    // The field is named after the mode's name, not its id.
    assert_eq!(
        input(&rt, &keys::value("round", "dark")).label.as_deref(),
        Some("round in Dark")
    );
    // Arrowing back asks for the first mode again, once.
    press_key(&mut rt, rune::Key::Left);
    assert_eq!(rt.state.sent.len(), 2);
    assert_eq!(
        sent_json(&rt)[1],
        json!({"type": "setMode", "collection": "c1", "mode": "light"})
    );
    assert_eq!(shown(&rt, &keys::value("round", "light")), "4");
}

#[test]
fn leaving_a_field_commits_it_for_the_mode_it_showed_and_the_switch_then_shows_the_other_mode() {
    let mut rt = window(Theme::Dark);
    enter(&mut rt, &keys::value("round", "light"), "9");
    click(&mut rt, "modes-dark");
    let sent = sent_json(&rt);
    assert_eq!(
        sent[0],
        json!({"type": "typed", "entry": {"type": "variableValue", "variable": "round", "mode": "light", "text": "9"}}),
        "the press on the switch left the field, which committed its text for the light mode"
    );
    assert_eq!(
        sent[1],
        json!({"type": "setMode", "collection": "c1", "mode": "dark"})
    );
    // The dark field shows what the dark mode holds, which the commit did not touch.
    assert_eq!(shown(&rt, &keys::value("round", "dark")), "12");
    click(&mut rt, "modes-light");
    assert_eq!(shown(&rt, &keys::value("round", "light")), "9");
}
