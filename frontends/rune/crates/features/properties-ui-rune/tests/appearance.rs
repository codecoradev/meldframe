//! The Margin and Appearance sections against the real app layer (E8.3.4): the fields that take typed text, the switches, the chip of
//! a field that is bound to a variable and the keys of the new controls.

mod common;

use common::*;
use meldframe_app::{BindField, Event};
use meldframe_ui_rune::bound::Theme;
use rune::Key;
use serde_json::{Value, json};

fn typed(id: &str, field: Value, text: &str) -> Value {
    json!({"type": "typed", "entry": {"type": "property", "id": id, "field": field, "text": text}})
}

#[test]
fn the_margin_the_opacity_and_the_radius_send_what_was_typed_as_a_typed_action_and_nothing_else() {
    let table: [(&str, &str, Value, &str); 5] = [
        (
            "margin-top",
            "kid",
            json!({"type": "margin", "side": "top"}),
            "9",
        ),
        (
            "margin-right",
            "kid",
            json!({"type": "margin", "side": "right"}),
            "8",
        ),
        (
            "margin-left",
            "kid",
            json!({"type": "margin", "side": "left"}),
            "7",
        ),
        ("opacity", "r1", json!({"type": "opacity"}), "33.3"),
        ("radius", "r1", json!({"type": "radius"}), "12"),
    ];
    for (field, node, app_field, text) in table {
        let mut rt = window(nodes(FILE), &[node], Theme::Dark);
        enter(&mut rt, field, text);
        press_key(&mut rt, Key::Enter);
        assert_eq!(
            sent_json(&rt),
            [typed(node, app_field, text)],
            "{field}: exactly one typed action"
        );
    }
}

#[test]
fn the_opacity_is_shown_as_a_whole_percentage_and_a_typed_percentage_is_the_app_layers_to_hold_to_its_range()
 {
    let mut rt = window(nodes(FILE), &["r1"], Theme::Dark);
    assert_eq!(shown(&rt, "opacity"), "100");
    enter(&mut rt, "opacity", "33.3");
    press_key(&mut rt, Key::Enter);
    assert_eq!(
        rt.state.app.state().properties.as_ref().unwrap().opacity,
        0.333
    );
    assert_eq!(
        shown(&rt, "opacity"),
        "33",
        "the field rounds to a whole percentage, as the web's does"
    );
    enter(&mut rt, "opacity", "101");
    press_key(&mut rt, Key::Enter);
    assert_eq!(shown(&rt, "opacity"), "33", "a refused text is put back");
    assert!(matches!(
        rt.state.app.take_events().last(),
        Some(Event::Refused { code }) if code == "invalid_value"
    ));
}

#[test]
fn the_switches_ask_for_the_other_value_and_follow_the_app_layer() {
    let mut rt = window(nodes(FILE), &["kid"], Theme::Dark);
    click(&mut rt, "prop-absolute");
    assert_eq!(
        sent_json(&rt),
        [
            json!({"type": "setProperty", "id": "kid", "property": {"property": "absolute", "value": true}})
        ]
    );
    assert!(rt.state.app.state().properties.as_ref().unwrap().absolute);
    assert!(checked(&rt, "prop-absolute"));
    click(&mut rt, "prop-absolute");
    assert_eq!(
        sent_json(&rt)[1]["property"],
        json!({"property": "absolute", "value": false})
    );
    // Clip content is a frame's: the row frame has it, a rectangle has none.
    let mut rt = window(nodes(FILE), &["row"], Theme::Dark);
    let clip = rt.state.app.state().properties.as_ref().unwrap().clip;
    click(&mut rt, "prop-clip");
    assert_eq!(
        sent_json(&rt)[0]["property"],
        json!({"property": "clip", "value": !clip})
    );
    assert!(
        window(nodes(FILE), &["r1"], Theme::Dark)
            .elements()
            .iter()
            .all(|e| e.key.as_deref() != Some("prop-clip"))
    );
}

#[test]
fn a_text_and_an_ellipse_have_no_corner_radius_field_and_a_rectangle_has() {
    // `sections.radius` is the app layer's: the canvas draws no corners on text and an ellipse takes its radius from its size.
    let file = nodes(
        r##"[{"id": "root", "type": "frame", "name": "Page", "x": 0, "y": 0, "w": 800, "h": 560},
        {"id": "e1", "type": "ellipse", "name": "Dot", "parentId": "root", "x": 0, "y": 0, "w": 10, "h": 10}]"##,
    );
    let has = |rt: &Rt| element(rt, "prop-radius").is_some();
    assert!(has(&window(nodes(FILE), &["r1"], Theme::Dark)));
    assert!(!has(&window(nodes(FILE), &["t1"], Theme::Dark)));
    assert!(!has(&window(file, &["e1"], Theme::Dark)));
}

fn bound() -> Rt {
    window_bound(
        nodes(FILE),
        &["r1"],
        Theme::Dark,
        &[
            ("r1", BindField::Opacity, "fade"),
            ("r1", BindField::Radius, "round"),
        ],
    )
}

#[test]
fn a_bound_field_is_a_chip_with_the_name_and_the_value_the_app_layer_gives_and_no_field() {
    let rt = bound();
    for (field, value) in [("opacity", "100 %"), ("radius", "4")] {
        assert_eq!(
            text(&rt, &format!("prop-{field}-bound"), "value").as_deref(),
            Some(value),
            "{field}"
        );
        assert_eq!(
            text(&rt, &format!("prop-{field}-bound"), "name").as_deref(),
            Some(if field == "radius" { "round" } else { "fade" })
        );
        assert!(
            element(&rt, &format!("prop-{field}")).is_none(),
            "{field}: the field is gone"
        );
    }
    let chip = must(&rt, "prop-opacity-bound");
    assert_eq!(chip.label.as_deref(), Some("Opacity bound to fade"));
    assert_eq!(chip.role, "group");
    // The app layer says what the bound fields are: the panel does not decide it.
    let p = rt.state.app.state().properties.clone().unwrap();
    assert_eq!(p.bound.len(), 2);
    assert!(p.bound.contains(&"opacity".to_owned()) && p.bound.contains(&"radius".to_owned()));
}

#[test]
fn detach_sends_the_unbind_the_field_comes_back_and_the_focus_goes_to_it() {
    let mut rt = bound();
    click(&mut rt, "prop-opacity-detach");
    assert_eq!(
        sent_json(&rt),
        [json!({"type": "bindProperty", "id": "r1", "field": "opacity", "variable": null})]
    );
    assert!(element(&rt, "prop-opacity-bound").is_none());
    assert_eq!(
        shown(&rt, "opacity"),
        "100",
        "the value the variable had comes to the field as a number"
    );
    assert_eq!(focused(&rt).and_then(|e| e.key).as_deref(), Some("input"));
    assert!(must(&rt, "prop-opacity").path.len() < focused(&rt).unwrap().path.len());
    assert!(
        focused(&rt).unwrap().path.contains("prop-opacity/"),
        "the focus is in the opacity field"
    );
    assert!(
        element(&rt, "prop-radius-bound").is_some(),
        "the other chip stays"
    );
}

#[test]
fn the_detach_button_is_named_for_the_variable_and_reaches_the_hit_area() {
    let rt = bound();
    let d = must(&rt, "prop-opacity-detach");
    assert_eq!(d.label.as_deref(), Some("Detach fade"));
    assert!(d.rect[2] >= 24.0 && d.rect[3] >= 24.0);
    assert!(d.focusable);
}

/// The text of the element keyed `key` inside the element keyed `within`.
fn text(rt: &Rt, within: &str, key: &str) -> Option<String> {
    let root = must(rt, within);
    rt.elements()
        .into_iter()
        .find(|e| e.key.as_deref() == Some(key) && e.path.starts_with(&format!("{}/", root.path)))
        .and_then(|e| e.text)
}

#[test]
fn tab_visits_the_margin_the_switch_and_the_appearance_after_the_size_and_leaves_a_disabled_position_out()
 {
    let mut rt = window_laid(nodes(FILE), &["kid"], Theme::Dark);
    let mut order = Vec::new();
    for _ in 0..13 {
        press_key(&mut rt, Key::Tab);
        let e = focused(&rt).expect("a focus");
        order.push(if e.key.as_deref() == Some("input") {
            let owner = rt
                .elements()
                .into_iter()
                .filter(|r| {
                    r.key.as_deref().is_some_and(|k| k.starts_with("prop-"))
                        && e.path.starts_with(&format!("{}/", r.path))
                })
                .max_by_key(|r| r.path.len());
            owner.and_then(|r| r.key).unwrap()
        } else {
            e.key.unwrap_or_default()
        });
    }
    assert_eq!(
        order,
        [
            "prop-name",
            "prop-w",
            "prop-h",
            "prop-sw-hug",
            "prop-sh-fixed",
            "prop-margin-top",
            "prop-margin-right",
            "prop-margin-bottom",
            "prop-margin-left",
            "prop-absolute",
            "prop-opacity",
            "prop-radius",
            "prop-name",
        ],
        "the position is out of the order, and the order goes round"
    );
}

#[test]
fn a_variable_that_is_not_there_keeps_the_chip_and_says_it_was_removed() {
    let mut rt = bound();
    variables_removed(&mut rt);
    let name = text(&rt, "prop-opacity-bound", "name").unwrap();
    assert_eq!(name, "fade (removed)");
    assert_eq!(
        must(&rt, "prop-opacity-detach").label.as_deref(),
        Some("Detach fade")
    );
    assert!(
        must(&rt, "prop-opacity-detach").focusable,
        "it can still be detached"
    );
}
