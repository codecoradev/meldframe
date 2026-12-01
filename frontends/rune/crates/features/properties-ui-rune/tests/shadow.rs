//! The Shadow section against the real app layer (E8.3.4): the five parts of a shadow as typed text, the Add and Remove buttons and the
//! limit of the app layer, names and hit areas, and the keys.

mod common;

use common::*;
use meldframe_app::{Action, Event, Property};
use meldframe_ui_rune::bound::{Colour, Theme, colour};
use rune::Key;
use serde_json::{Value, json};

fn typed(field: Value, text: &str) -> Value {
    json!({"type": "typed", "entry": {"type": "property", "id": "r1", "field": field, "text": text}})
}

fn shadow(index: usize, part: &str) -> Value {
    json!({"type": "shadow", "index": index, "part": {"type": part}})
}

#[test]
fn every_part_of_a_shadow_sends_what_was_typed_as_a_typed_action_and_nothing_else() {
    let ink = colour(Theme::Dark, Colour::Danger).hex();
    let table: [(&str, Value, String); 5] = [
        ("shadow-1-color", shadow(1, "color"), ink),
        ("shadow-1-x", shadow(1, "x"), "3".into()),
        ("shadow-1-y", shadow(1, "y"), "-2.5".into()),
        ("shadow-1-blur", shadow(1, "blur"), "20".into()),
        ("shadow-1-spread", shadow(1, "spread"), "4".into()),
    ];
    for (field, app_field, text) in table {
        let mut rt = window_shadowed(2, Theme::Dark);
        enter(&mut rt, field, &text);
        press_key(&mut rt, Key::Enter);
        assert_eq!(
            sent_json(&rt),
            [typed(app_field, &text)],
            "{field}: exactly one typed action, for the second shadow"
        );
    }
}

#[test]
fn a_part_changes_its_shadow_alone_and_a_negative_blur_is_refused_and_put_back() {
    let mut rt = window_shadowed(2, Theme::Dark);
    let before = rt.state.app.state().properties.clone().unwrap().shadows;
    enter(&mut rt, "shadow-1-x", "9");
    press_key(&mut rt, Key::Enter);
    let after = rt.state.app.state().properties.clone().unwrap().shadows;
    assert_eq!((after[0].clone(), after[1].x), (before[0].clone(), 9.0));
    assert_eq!(shown(&rt, "shadow-1-x"), "9");
    enter(&mut rt, "shadow-0-blur", "-1");
    press_key(&mut rt, Key::Enter);
    assert_eq!(shown(&rt, "shadow-0-blur"), "8");
    assert!(matches!(
        rt.state.app.take_events().last(),
        Some(Event::Refused { code }) if code == "invalid_value"
    ));
}

#[test]
fn add_sends_the_add_up_to_the_limit_of_the_app_layer_and_is_disabled_there() {
    let mut rt = window(nodes(FILE), &["r1"], Theme::Dark);
    assert!(element(&rt, "prop-shadow-0").is_none());
    click(&mut rt, "prop-shadow-add");
    assert_eq!(
        sent_json(&rt),
        [
            json!({"type": "setProperty", "id": "r1", "property": {"property": "addShadow", "value": {}}})
        ]
    );
    let max = rt
        .state
        .app
        .state()
        .properties
        .as_ref()
        .unwrap()
        .max_shadows;
    for _ in 1..max {
        click(&mut rt, "prop-shadow-add");
    }
    assert_eq!(
        rt.state
            .app
            .state()
            .properties
            .as_ref()
            .unwrap()
            .shadows
            .len(),
        max
    );
    assert!(
        !must(&rt, "prop-shadow-add").focusable,
        "at the limit it is disabled"
    );
    let sent = rt.state.sent.len();
    click(&mut rt, "prop-shadow-add");
    assert_eq!(rt.state.sent.len(), sent, "and sends nothing");
}

#[test]
fn remove_sends_the_remove_of_its_own_shadow_and_the_blocks_follow_the_app_layer() {
    let mut rt = window_shadowed(2, Theme::Dark);
    enter(&mut rt, "shadow-1-x", "9");
    press_key(&mut rt, Key::Enter);
    rt.state.sent.clear();
    click(&mut rt, "prop-shadow-0-remove");
    assert_eq!(
        sent_json(&rt),
        [
            json!({"type": "setProperty", "id": "r1", "property": {"property": "removeShadow", "value": 0}})
        ]
    );
    let shadows = rt.state.app.state().properties.clone().unwrap().shadows;
    assert_eq!(shadows.len(), 1);
    assert_eq!(
        shadows[0].x, 9.0,
        "the second shadow is the one that is left"
    );
    assert!(element(&rt, "prop-shadow-1").is_none());
    assert_eq!(shown(&rt, "shadow-0-x"), "9", "its fields show its values");
    // The button of the second shadow removes the second one.
    let mut rt = window_shadowed(2, Theme::Dark);
    enter(&mut rt, "shadow-1-x", "9");
    press_key(&mut rt, Key::Enter);
    rt.state.sent.clear();
    click(&mut rt, "prop-shadow-1-remove");
    assert_eq!(sent_json(&rt)[0]["property"]["value"], 1);
    let shadows = rt.state.app.state().properties.clone().unwrap().shadows;
    assert_eq!((shadows.len(), shadows[0].x), (1, 0.0));
}

#[test]
fn the_controls_of_a_shadow_are_named_by_its_number_and_reach_the_hit_area() {
    let rt = window_shadowed(2, Theme::Light);
    let name = |f: &str| input(&rt, f).label.unwrap();
    assert_eq!(name("shadow-1-color"), "Shadow 2 colour");
    assert_eq!(name("shadow-0-x"), "Shadow 1 x");
    assert_eq!(name("shadow-0-spread"), "Shadow 1 spread");
    assert_eq!(
        must(&rt, "prop-shadow-0").label.as_deref(),
        Some("Shadow 1")
    );
    for key in [
        "prop-shadow-0-remove",
        "prop-shadow-1-remove",
        "prop-shadow-add",
    ] {
        let e = must(&rt, key);
        assert!(
            e.rect[2] >= 24.0 && e.rect[3] >= 24.0,
            "{key}: {:?}",
            e.rect
        );
        assert!(e.focusable && e.label.is_some(), "{key}");
    }
    assert_eq!(
        must(&rt, "prop-shadow-1-remove").label.as_deref(),
        Some("Remove shadow 2")
    );
}

#[test]
fn tab_goes_through_a_shadow_the_colour_the_remove_button_and_the_four_numbers_then_the_next() {
    let mut rt = window_shadowed(1, Theme::Dark);
    let mut order = Vec::new();
    for _ in 0..30 {
        press_key(&mut rt, Key::Tab);
        let e = focused(&rt).expect("a focus");
        let key = if e.key.as_deref() == Some("input") {
            rt.elements()
                .into_iter()
                .filter(|r| {
                    r.key.as_deref().is_some_and(|k| k.starts_with("prop-"))
                        && e.path.starts_with(&format!("{}/", r.path))
                })
                .max_by_key(|r| r.path.len())
                .and_then(|r| r.key)
                .unwrap()
        } else {
            e.key.unwrap_or_default()
        };
        order.push(key);
    }
    let at = order.iter().position(|k| k == "prop-border-color").unwrap();
    assert_eq!(
        &order[at + 1..at + 8],
        [
            "prop-shadow-0-color",
            "prop-shadow-0-remove",
            "prop-shadow-0-x",
            "prop-shadow-0-y",
            "prop-shadow-0-blur",
            "prop-shadow-0-spread",
            "prop-shadow-add",
        ]
    );
}

#[test]
fn a_draft_in_a_shadow_that_is_removed_does_not_come_back_in_the_shadow_that_is_added_after_it() {
    let mut rt = window_shadowed(2, Theme::Dark);
    let original = shown(&rt, "shadow-1-x");
    enter(&mut rt, "shadow-1-x", "77");
    assert_eq!(shown(&rt, "shadow-1-x"), "77");
    // Another actor (or the person, from the keyboard) removes the second shadow before the draft is committed.
    act(
        &mut rt,
        Action::SetProperty {
            id: "r1".into(),
            property: Property::RemoveShadow(1),
        },
    );
    assert!(element(&rt, "prop-shadow-1").is_none());
    act(
        &mut rt,
        Action::SetProperty {
            id: "r1".into(),
            property: Property::AddShadow {},
        },
    );
    assert_eq!(
        shown(&rt, "shadow-1-x"),
        original,
        "the new second shadow shows what the app layer says"
    );
}
