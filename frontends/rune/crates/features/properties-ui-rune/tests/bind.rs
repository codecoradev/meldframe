//! The bind button and the picker against the real app layer (E8.3.4, second box): the picker opens and closes by app state
//! (`Event::PickerChanged`), whoever asks, a row binds the field, the search is the app layer's, and the keys and names.

mod common;

use common::*;
use meldframe_app::{Action, BindField, Event};
use meldframe_ui_rune::bound::Theme;
use rune::Key;
use serde_json::json;

fn file() -> Rt {
    window_bound(nodes(FILE), &["r1"], Theme::Dark, &[])
}

fn open_opacity(rt: &mut Rt) {
    act(
        rt,
        Action::OpenPicker {
            id: "r1".into(),
            field: BindField::Opacity,
        },
    );
}

fn changed(rt: &mut Rt) -> usize {
    rt.state
        .app
        .take_events()
        .iter()
        .filter(|e| matches!(e, Event::PickerChanged {}))
        .count()
}

fn is_open(rt: &Rt) -> bool {
    element(rt, "picker").is_some()
}

#[test]
fn the_picker_opens_and_closes_with_the_app_state_whoever_asks() {
    let mut rt = file();
    assert!(!is_open(&rt));
    changed(&mut rt);
    open_opacity(&mut rt);
    assert_eq!(changed(&mut rt), 1, "the app layer says the picker changed");
    assert!(is_open(&rt), "and the popover is there with its rows");
    assert!(
        element(&rt, "picker-row-fade").is_some() && element(&rt, "picker-row-round").is_some()
    );
    act(&mut rt, Action::ClosePicker {});
    assert_eq!(changed(&mut rt), 1);
    assert!(!is_open(&rt));
    // The selection moving closes it in the app layer, and the view follows without a press of its own.
    open_opacity(&mut rt);
    changed(&mut rt);
    act(
        &mut rt,
        Action::Select {
            ids: vec!["t1".into()],
        },
    );
    assert!(rt.state.app.state().picker.is_none());
    assert_eq!(changed(&mut rt), 1);
    assert!(!is_open(&rt));
}

#[test]
fn the_button_asks_for_the_picker_of_its_field_and_a_second_press_closes_it() {
    let mut rt = file();
    click(&mut rt, "prop-opacity-bind");
    assert_eq!(
        sent_json(&rt),
        [json!({"type": "openPicker", "id": "r1", "field": "opacity"})]
    );
    assert!(is_open(&rt));
    assert_eq!(
        rt.state.app.state().picker.as_ref().unwrap().field,
        BindField::Opacity
    );
    click(&mut rt, "prop-opacity-bind");
    assert_eq!(sent_json(&rt)[1], json!({"type": "closePicker"}));
    assert!(!is_open(&rt));
    // Only the field it was opened for has a popover.
    click(&mut rt, "prop-radius-bind");
    assert_eq!(
        rt.state.app.state().picker.as_ref().unwrap().field,
        BindField::Radius
    );
    assert!(element(&rt, "picker-row-round").is_some());
}

#[test]
fn escape_and_a_press_outside_ask_the_app_layer_to_close_it() {
    let mut rt = file();
    click(&mut rt, "prop-opacity-bind");
    rt.state.sent.clear();
    press_key(&mut rt, Key::Escape);
    assert_eq!(sent_json(&rt), [json!({"type": "closePicker"})]);
    assert!(!is_open(&rt));
    open_opacity(&mut rt);
    rt.state.sent.clear();
    click(&mut rt, "section-position");
    assert_eq!(sent_json(&rt)[0], json!({"type": "closePicker"}));
    assert!(!is_open(&rt));
}

#[test]
fn a_row_binds_the_field_and_the_app_layer_closes_the_picker() {
    let mut rt = file();
    open_opacity(&mut rt);
    rt.state.sent.clear();
    click(&mut rt, "picker-row-fade");
    assert_eq!(
        sent_json(&rt),
        [json!({"type": "bindProperty", "id": "r1", "field": "opacity", "variable": "fade"})]
    );
    assert!(!is_open(&rt));
    assert!(
        element(&rt, "prop-opacity-bound").is_some(),
        "the field is a chip now"
    );
    // Detach, and the picker lists the variable as the one the field is not bound to.
    click(&mut rt, "prop-opacity-detach");
    open_opacity(&mut rt);
    assert!(!checked(&rt, "picker-row-fade") && !checked(&rt, "picker-row-round"));
}

#[test]
fn the_search_is_the_app_layers_and_an_empty_result_and_a_file_with_none_say_so() {
    let mut rt = file();
    open_opacity(&mut rt);
    enter(&mut rt, "picker-query", " FA ");
    press_key(&mut rt, Key::Enter);
    assert_eq!(
        sent_json(&rt).last().unwrap(),
        &json!({"type": "setPickerQuery", "query": " FA "}),
        "what was typed is sent as typed"
    );
    assert_eq!(rt.state.app.state().picker.as_ref().unwrap().query, "FA");
    assert_eq!(
        shown(&rt, "picker-query"),
        "FA",
        "the field shows the app layer's trimmed text"
    );
    assert!(
        element(&rt, "picker-row-fade").is_some() && element(&rt, "picker-row-round").is_none()
    );
    enter(&mut rt, "picker-query", "zzz");
    press_key(&mut rt, Key::Enter);
    assert!(element(&rt, "picker-row-fade").is_none());
    assert_eq!(
        must(&rt, "picker-empty").text.as_deref(),
        Some("No variable matches the search.")
    );
    let mut plain = window(nodes(FILE), &["r1"], Theme::Dark);
    act(
        &mut plain,
        Action::OpenPicker {
            id: "r1".into(),
            field: BindField::Fill,
        },
    );
    assert_eq!(
        must(&plain, "picker-empty").text.as_deref(),
        Some("This file has no color variables.")
    );
    assert_eq!(
        must(&plain, "picker-note").text.as_deref(),
        Some("Only color variables are shown for Fill.")
    );
}

#[test]
fn the_names_roles_and_hit_areas_of_the_button_and_the_rows() {
    let mut rt = file();
    let b = must(&rt, "prop-opacity-bind");
    assert_eq!(b.label.as_deref(), Some("Bind Opacity to a variable"));
    assert!(b.rect[2] >= 24.0 && b.rect[3] >= 24.0 && b.focusable);
    open_opacity(&mut rt);
    for id in ["fade", "round"] {
        let r = must(&rt, &format!("picker-row-{id}"));
        assert_eq!((r.role, r.label.as_deref()), ("button", Some(id)));
        assert_eq!(r.description.as_deref(), Some("appearance"));
        assert!(r.rect[3] >= 24.0 && r.focusable);
    }
    assert_eq!(
        must(&rt, "picker-rows").label.as_deref(),
        Some("Variables for Opacity")
    );
}

#[test]
fn opening_it_with_the_keyboard_takes_the_focus_to_the_search_and_a_row_is_pressed_with_return() {
    let mut rt = file();
    click(&mut rt, "prop-opacity-bind");
    let f = focused(&rt).expect("the focus is somewhere");
    assert!(
        f.path.contains("prop-picker-query/"),
        "the search has the focus: {}",
        f.path
    );
    press_key(&mut rt, Key::Tab);
    let f = focused(&rt).unwrap();
    assert!(
        f.key
            .as_deref()
            .is_some_and(|k| k.starts_with("picker-row-")),
        "{:?}",
        f.key
    );
    while focused(&rt).and_then(|e| e.key).as_deref() != Some("picker-row-fade") {
        press_key(&mut rt, Key::Tab);
    }
    rt.state.sent.clear();
    press_key(&mut rt, Key::Enter);
    assert_eq!(sent_json(&rt)[0]["variable"], "fade");
    assert!(!is_open(&rt));
}

#[test]
fn text_typed_in_the_search_and_not_committed_is_forgotten_when_the_picker_closes_and_opens_again()
{
    let mut rt = file();
    open_opacity(&mut rt);
    rt.state.sent.clear();
    enter(&mut rt, "picker-query", "fa");
    assert_eq!(shown(&rt, "picker-query"), "fa", "the draft is on screen");
    assert!(
        element(&rt, "picker-row-round").is_some(),
        "and nothing was sent: the rows are not filtered"
    );
    assert!(rt.state.sent.is_empty());
    act(&mut rt, Action::ClosePicker {});
    open_opacity(&mut rt);
    assert_eq!(rt.state.app.state().picker.as_ref().unwrap().query, "");
    assert_eq!(
        shown(&rt, "picker-query"),
        "",
        "the field shows the app layer's query, not the draft of the picker that closed"
    );
    assert!(
        element(&rt, "picker-row-fade").is_some() && element(&rt, "picker-row-round").is_some()
    );
}
