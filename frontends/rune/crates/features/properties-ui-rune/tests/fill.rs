//! The Fill section against the real app layer (E8.3.4): the types it offers, the type switch, the colour field and the chip of a bound
//! fill, the gradient (angle, stops, the bar, Add and Remove and the limits of the app layer) and the keys.

mod common;

use common::*;
use meldframe_app::{FillKind, Property};
use meldframe_ui_rune::bound::{Colour, Theme, colour};
use rune::Key;
use serde_json::{Value, json};

fn typed(id: &str, field: Value, text: &str) -> Value {
    json!({"type": "typed", "entry": {"type": "property", "id": id, "field": field, "text": text}})
}

fn linear() -> Rt {
    window_set(
        "r1",
        Theme::Dark,
        vec![Property::FillType(FillKind::Linear)],
    )
}

fn props(rt: &Rt) -> meldframe_app::Properties {
    rt.state.app.state().properties.clone().unwrap()
}

fn options(rt: &Rt) -> Vec<String> {
    let group = must(rt, "prop-fill-type");
    rt.elements()
        .into_iter()
        .filter(|e| e.role == "radio" && e.path.starts_with(&format!("{}/", group.path)))
        .filter_map(|e| e.label)
        .collect()
}

#[test]
fn the_types_offered_are_the_ones_the_app_layer_says_the_node_can_take() {
    let rt = window(nodes(FILE), &["r1"], Theme::Dark);
    assert_eq!(options(&rt), ["Solid", "Linear", "Radial", "Image", "None"]);
    let rt = window(nodes(FILE), &["t1"], Theme::Dark);
    assert_eq!(
        options(&rt),
        ["Solid", "None"],
        "the canvas paints no gradient or image on a text"
    );
    let p = props(&rt);
    assert!(!p.gradient_allowed && !p.image_allowed);
}

#[test]
fn a_press_on_a_type_sends_it_and_one_on_the_type_the_fill_has_sends_nothing() {
    let mut rt = window(nodes(FILE), &["r1"], Theme::Dark);
    assert!(checked(&rt, "prop-fill-type-solid"));
    click(&mut rt, "prop-fill-type-solid");
    assert!(rt.state.sent.is_empty());
    click(&mut rt, "prop-fill-type-linear");
    assert_eq!(
        sent_json(&rt),
        [
            json!({"type": "setProperty", "id": "r1", "property": {"property": "fillType", "value": "linear"}})
        ]
    );
    let p = props(&rt);
    assert_eq!(
        (p.fill_kind, p.gradient.unwrap().stops.len()),
        (FillKind::Linear, 2)
    );
    assert!(checked(&rt, "prop-fill-type-linear"));
    click(&mut rt, "prop-fill-type-none");
    assert_eq!(props(&rt).fill_kind, FillKind::None);
    assert!(
        element(&rt, "prop-fill").is_none(),
        "no colour field for none"
    );
}

#[test]
fn the_image_type_asks_the_app_layer_for_the_picker_and_changes_no_fill() {
    let mut rt = window(nodes(FILE), &["r1"], Theme::Dark);
    click(&mut rt, "prop-fill-type-image");
    assert_eq!(sent_json(&rt), [json!({"type": "openAssets", "id": "r1"})]);
    assert_eq!(rt.state.app.state().assets.target.as_deref(), Some("r1"));
    assert_eq!(
        props(&rt).fill_kind,
        FillKind::Solid,
        "choosing the type makes no image"
    );
}

#[test]
fn the_colour_and_the_gradient_send_what_was_typed_as_a_typed_action_and_nothing_else() {
    let ink = colour(Theme::Dark, Colour::Danger).hex();
    let table: [(&str, Value, String, bool); 4] = [
        ("fill", json!({"type": "fill"}), ink.clone(), false),
        (
            "gradient-angle",
            json!({"type": "gradientAngle"}),
            "45".into(),
            true,
        ),
        (
            "gradient-0-color",
            json!({"type": "stopColor", "index": 0}),
            ink,
            true,
        ),
        (
            "gradient-1-pos",
            json!({"type": "stopPos", "index": 1}),
            "80".into(),
            true,
        ),
    ];
    for (field, app_field, text, gradient) in table {
        let mut rt = if gradient {
            linear()
        } else {
            window(nodes(FILE), &["r1"], Theme::Dark)
        };
        enter(&mut rt, field, &text);
        press_key(&mut rt, Key::Enter);
        assert_eq!(sent_json(&rt), [typed("r1", app_field, &text)], "{field}");
    }
}

#[test]
fn the_angle_the_stops_and_the_bar_show_the_gradient_of_the_app_layer() {
    let mut rt = linear();
    let g = props(&rt).gradient.unwrap();
    assert_eq!(shown(&rt, "gradient-angle"), "180");
    assert_eq!(shown(&rt, "gradient-0-pos"), "0");
    assert_eq!(shown(&rt, "gradient-1-pos"), "100");
    assert_eq!(shown(&rt, "gradient-1-color"), g.stops[1].color);
    assert_eq!(
        must(&rt, "prop-gradient-bar").label.as_deref(),
        Some("Gradient, 2 stops")
    );
    enter(&mut rt, "gradient-1-pos", "66.66");
    press_key(&mut rt, Key::Enter);
    assert_eq!(
        shown(&rt, "gradient-1-pos"),
        "66.7",
        "a tenth of a percent, as the web's"
    );
    assert_eq!(props(&rt).gradient.unwrap().stops[1].pos, 0.667);
}

#[test]
fn a_radial_gradient_has_no_angle() {
    let rt = window_set(
        "r1",
        Theme::Dark,
        vec![Property::FillType(FillKind::Radial)],
    );
    assert!(element(&rt, "prop-gradient-angle").is_none());
    assert!(element(&rt, "prop-gradient-bar").is_some());
}

#[test]
fn add_and_remove_send_their_own_action_and_the_limits_of_the_app_layer_disable_them() {
    let mut rt = linear();
    assert!(
        !must(&rt, "prop-gradient-0-remove").focusable,
        "two stops are the fewest"
    );
    click(&mut rt, "prop-gradient-add");
    assert_eq!(
        sent_json(&rt)[0],
        json!({"type": "setProperty", "id": "r1", "property": {"property": "addGradientStop", "value": {}}})
    );
    assert_eq!(props(&rt).gradient.unwrap().stops.len(), 3);
    assert_eq!(
        must(&rt, "prop-gradient-bar").label.as_deref(),
        Some("Gradient, 3 stops")
    );
    click(&mut rt, "prop-gradient-1-remove");
    assert_eq!(
        sent_json(&rt)[1]["property"],
        json!({"property": "removeGradientStop", "value": 1})
    );
    assert_eq!(props(&rt).gradient.unwrap().stops.len(), 2);
    let max = props(&rt).max_stops;
    for _ in 2..max {
        click(&mut rt, "prop-gradient-add");
    }
    assert_eq!(props(&rt).gradient.unwrap().stops.len(), max);
    assert!(
        !must(&rt, "prop-gradient-add").focusable,
        "the most is the app layer's"
    );
    let sent = rt.state.sent.len();
    click(&mut rt, "prop-gradient-add");
    assert_eq!(rt.state.sent.len(), sent);
}

#[test]
fn a_bound_fill_is_a_chip_with_a_swatch_and_detach_brings_the_field_back() {
    let mut rt = window_bound(
        nodes(FILE),
        &["r1"],
        Theme::Dark,
        &[("r1", meldframe_app::BindField::Fill, "bg")],
    );
    assert!(element(&rt, "prop-fill").is_none());
    let chip = must(&rt, "prop-fill-bound");
    assert_eq!(chip.label.as_deref(), Some("fill bound to bg"));
    assert!(
        rt.elements()
            .iter()
            .any(|e| e.key.as_deref() == Some("swatch")
                && e.path.starts_with(&format!("{}/", chip.path)))
    );
    click(&mut rt, "prop-fill-detach");
    assert_eq!(
        sent_json(&rt),
        [json!({"type": "bindProperty", "id": "r1", "field": "fill", "variable": null})]
    );
    assert!(element(&rt, "prop-fill-bound").is_none());
    assert_eq!(shown(&rt, "fill"), props(&rt).fill);
    assert!(
        focused(&rt).unwrap().path.contains("prop-fill/"),
        "the focus is in the fill field"
    );
}

#[test]
fn tab_visits_the_type_the_colour_and_for_a_gradient_the_angle_the_stops_and_the_add_button() {
    let mut rt = linear();
    let mut order = Vec::new();
    for _ in 0..24 {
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
    let at = order
        .iter()
        .position(|k| k == "prop-fill-type-linear")
        .unwrap();
    assert_eq!(
        &order[at..at + 8],
        [
            "prop-fill-type-linear",
            "prop-gradient-angle",
            "prop-gradient-0-color",
            "prop-gradient-0-pos",
            "prop-gradient-1-color",
            "prop-gradient-1-pos",
            "prop-gradient-add",
            "prop-border-width",
        ],
        "the remove buttons are disabled at two stops and out of the order"
    );
}

#[test]
fn arrows_choose_as_they_move_so_the_gradients_are_an_undo_step_each_and_image_opens_the_picker() {
    // As the web's segmented control does: a choice is made by moving onto it, and the Image type opens the picker.
    let mut rt = window(nodes(FILE), &["r1"], Theme::Dark);
    click(&mut rt, "prop-fill-type-solid");
    rt.state.sent.clear();
    press_key(&mut rt, Key::Right);
    press_key(&mut rt, Key::Right);
    assert_eq!(props(&rt).fill_kind, FillKind::Radial);
    assert_eq!(
        sent_json(&rt)
            .iter()
            .map(|a| a["property"]["value"].clone())
            .collect::<Vec<_>>(),
        [json!("linear"), json!("radial")],
        "Linear and Radial are one SetProperty each, so one undo step each"
    );
    press_key(&mut rt, Key::Right);
    assert_eq!(
        sent_json(&rt).last().unwrap(),
        &json!({"type": "openAssets", "id": "r1"})
    );
    assert_eq!(
        props(&rt).fill_kind,
        FillKind::Radial,
        "the image is not chosen yet"
    );
    assert_eq!(
        focused(&rt).and_then(|e| e.key).as_deref(),
        Some("prop-fill-type-image"),
        "the focus is still on the segment while the list is read"
    );
    let request = rt.state.app.state().assets.request;
    act(
        &mut rt,
        meldframe_app::Action::AssetsLoaded {
            request,
            after: None,
            page: meldframe_app::AssetPage {
                assets: assets(0, 3),
                next: None,
            },
        },
    );
    assert_eq!(
        focused(&rt).and_then(|e| e.key).as_deref(),
        Some("image-tile-0"),
        "and goes to the first tile once there is one, leaving the radio group"
    );
}

#[test]
fn a_fill_type_the_switch_does_not_list_shows_no_segment_chosen_and_the_first_is_the_tab_stop() {
    let mut rt = window(nodes(FILE), &["r1"], Theme::Dark);
    // The node holds a gradient, but the app layer says gradients cannot be painted here: the switch has no Linear to show.
    rt.update(|s, _| {
        let mut p = s.app.state().properties.clone().expect("a selected node");
        p.fill_kind = FillKind::Linear;
        p.gradient_allowed = false;
        s.props_override = Some(p);
    });
    settle(&mut rt);
    assert_eq!(options(&rt), ["Solid", "Image", "None"]);
    for key in [
        "prop-fill-type-solid",
        "prop-fill-type-image",
        "prop-fill-type-none",
    ] {
        assert!(!checked(&rt, key), "{key} is not what the node has");
    }
    let mut visited = Vec::new();
    for _ in 0..40 {
        press_key(&mut rt, Key::Tab);
        visited.extend(focused(&rt).and_then(|e| e.key));
    }
    let mut stops: Vec<_> = visited
        .iter()
        .filter(|k| k.starts_with("prop-fill-type-"))
        .collect();
    // Tab wraps round the panel within the 40 presses, so the stop is visited more than once.
    stops.dedup();
    assert_eq!(
        stops,
        ["prop-fill-type-solid"],
        "the group is one Tab stop, at its first segment (Rune's rule when no segment is selected)"
    );
}
