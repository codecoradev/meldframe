//! The Text and Border sections against the real app layer (E8.3.4): the fields that take typed text, the weight menu, the alignment,
//! the position of the border and the Remove button, and the keys of the new controls.

mod common;

use common::*;
use meldframe_app::Event;
use meldframe_protocol::{BorderPosition, TextAlign};
use meldframe_ui_rune::bound::{Colour, Theme, colour};
use rune::Key;
use serde_json::{Value, json};

fn typed(id: &str, field: Value, text: &str) -> Value {
    json!({"type": "typed", "entry": {"type": "property", "id": id, "field": field, "text": text}})
}

fn props(rt: &Rt) -> meldframe_app::Properties {
    rt.state.app.state().properties.clone().unwrap()
}

#[test]
fn the_font_size_and_the_border_send_what_was_typed_as_a_typed_action_and_nothing_else() {
    let ink = colour(Theme::Dark, Colour::Danger).hex();
    let table: [(&str, &str, Value, String); 3] = [
        ("fontSize", "t1", json!({"type": "fontSize"}), "18".into()),
        (
            "border-width",
            "r1",
            json!({"type": "borderWidth"}),
            "3".into(),
        ),
        ("border-color", "r1", json!({"type": "borderColor"}), ink),
    ];
    for (field, node, app_field, text) in table {
        let mut rt = window(nodes(FILE), &[node], Theme::Dark);
        enter(&mut rt, field, &text);
        press_key(&mut rt, Key::Enter);
        assert_eq!(
            sent_json(&rt),
            [typed(node, app_field, &text)],
            "{field}: exactly one typed action"
        );
    }
}

#[test]
fn a_font_size_of_zero_is_refused_by_the_app_layer_and_put_back() {
    let mut rt = window(nodes(FILE), &["t1"], Theme::Dark);
    let before = shown(&rt, "fontSize");
    enter(&mut rt, "fontSize", "0");
    press_key(&mut rt, Key::Enter);
    assert_eq!(shown(&rt, "fontSize"), before);
    assert!(matches!(
        rt.state.app.take_events().last(),
        Some(Event::Refused { code }) if code == "invalid_value"
    ));
}

#[test]
fn the_text_section_is_a_texts_alone() {
    let has = |select: &str| {
        let rt = window(nodes(FILE), &[select], Theme::Dark);
        element(&rt, "section-text").is_some()
    };
    assert!(has("t1"));
    assert!(!has("r1") && !has("row"));
}

#[test]
fn the_weight_menu_opens_lists_the_nine_weights_and_a_row_sends_the_weight_and_closes() {
    let mut rt = window_styled("t1", Theme::Dark);
    let trigger = must(&rt, "prop-fontWeight");
    assert_eq!(trigger.label.as_deref(), Some("Font weight, Bold"));
    assert!(element(&rt, "weight-100").is_none(), "closed: no row");
    click(&mut rt, "prop-fontWeight");
    let rows: Vec<_> = (1..=9)
        .map(|i| must(&rt, &format!("weight-{}", i * 100)).label.unwrap())
        .collect();
    assert_eq!(
        rows,
        [
            "Thin",
            "Extra Light",
            "Light",
            "Regular",
            "Medium",
            "Semi Bold",
            "Bold",
            "Extra Bold",
            "Black"
        ]
    );
    click(&mut rt, "weight-900");
    assert_eq!(
        sent_json(&rt),
        [
            json!({"type": "setProperty", "id": "t1", "property": {"property": "fontWeight", "value": 900}})
        ]
    );
    assert_eq!(props(&rt).font_weight, Some(900));
    assert!(element(&rt, "weight-100").is_none(), "a row closes it");
    assert_eq!(
        must(&rt, "prop-fontWeight").label.as_deref(),
        Some("Font weight, Black")
    );
}

#[test]
fn the_row_of_the_weight_the_node_has_sends_nothing_and_escape_closes_the_menu() {
    let mut rt = window_styled("t1", Theme::Dark);
    click(&mut rt, "prop-fontWeight");
    click(&mut rt, "weight-700");
    assert!(rt.state.sent.is_empty());
    assert!(element(&rt, "weight-700").is_none());
    click(&mut rt, "prop-fontWeight");
    assert!(element(&rt, "weight-700").is_some());
    press_key(&mut rt, Key::Escape);
    assert!(element(&rt, "weight-700").is_none(), "Escape closes it");
    assert!(rt.state.sent.is_empty());
}

#[test]
fn the_menu_goes_with_the_selection() {
    let mut rt = window_styled("t1", Theme::Dark);
    click(&mut rt, "prop-fontWeight");
    assert!(element(&rt, "weight-700").is_some());
    act(
        &mut rt,
        meldframe_app::Action::Select {
            ids: vec!["r1".into()],
        },
    );
    act(
        &mut rt,
        meldframe_app::Action::Select {
            ids: vec!["t1".into()],
        },
    );
    assert!(
        element(&rt, "weight-700").is_none(),
        "it does not come back open on another node"
    );
}

#[test]
fn the_alignment_is_a_choice_that_sends_the_alignment_and_names_what_it_aligns() {
    let mut rt = window_styled("t1", Theme::Dark);
    assert!(checked(&rt, "prop-textAlign-center"));
    assert_eq!(
        must(&rt, "prop-textAlign-center").label.as_deref(),
        Some("Align center")
    );
    click(&mut rt, "prop-textAlign-center");
    assert!(
        rt.state.sent.is_empty(),
        "the alignment the text has is no action"
    );
    click(&mut rt, "prop-textAlign-right");
    assert_eq!(
        sent_json(&rt),
        [
            json!({"type": "setProperty", "id": "t1", "property": {"property": "textAlign", "value": "right"}})
        ]
    );
    assert_eq!(props(&rt).text_align, Some(TextAlign::Right));
    assert!(checked(&rt, "prop-textAlign-right"));
}

#[test]
fn the_position_of_a_border_shows_only_with_a_border_and_a_choice_sends_it() {
    let rt = window(nodes(FILE), &["r1"], Theme::Dark);
    assert!(
        element(&rt, "prop-border-position").is_none()
            && element(&rt, "prop-border-remove").is_none()
    );
    let mut rt = window_styled("r1", Theme::Dark);
    assert!(checked(&rt, "prop-border-position-center"));
    click(&mut rt, "prop-border-position-outside");
    assert_eq!(
        sent_json(&rt),
        [
            json!({"type": "setProperty", "id": "r1", "property": {"property": "borderPosition", "value": "outside"}})
        ]
    );
    assert_eq!(props(&rt).border.position, BorderPosition::Outside);
}

#[test]
fn remove_sends_the_width_zero_as_typed_text_keeps_the_focus_on_the_width_field_and_is_one_undo_step()
 {
    let mut rt = window_styled("r1", Theme::Dark);
    let before = props(&rt).border;
    click(&mut rt, "prop-border-remove");
    assert_eq!(
        sent_json(&rt),
        [typed("r1", json!({"type": "borderWidth"}), "0")]
    );
    let after = props(&rt).border;
    assert_eq!(after.width, 0.0);
    assert_eq!(
        (after.color.clone(), after.position),
        (before.color.clone(), before.position)
    );
    assert!(
        element(&rt, "prop-border-remove").is_none(),
        "the button goes with the border"
    );
    let focus = focused(&rt).expect("the focus did not fall to the page");
    assert!(focus.path.contains("prop-border-width/"), "{}", focus.path);
    act(&mut rt, meldframe_app::Action::Undo {});
    assert_eq!(props(&rt).border, before, "one undo brings all three back");
}

#[test]
fn tab_visits_the_text_style_the_border_and_the_add_shadow_button_and_the_order_goes_round() {
    let mut rt = window_styled("t1", Theme::Dark);
    let mut order = Vec::new();
    for _ in 0..15 {
        press_key(&mut rt, Key::Tab);
        let e = focused(&rt).expect("a focus");
        order.push(e.key.clone().unwrap_or_default());
        if e.key.as_deref() == Some("input") {
            let owner = rt
                .elements()
                .into_iter()
                .filter(|r| {
                    r.key.as_deref().is_some_and(|k| k.starts_with("prop-"))
                        && e.path.starts_with(&format!("{}/", r.path))
                })
                .max_by_key(|r| r.path.len());
            *order.last_mut().unwrap() = owner.and_then(|r| r.key).unwrap();
        }
    }
    assert_eq!(
        &order[7..],
        [
            "prop-opacity",
            "prop-fontSize",
            "prop-fontWeight",
            "prop-textAlign-center",
            "prop-border-width",
            "prop-border-color",
            "prop-shadow-add",
            "prop-name",
        ],
    );
}
