//! The bind buttons of a variable's row, against the real app layer: a button binds the variable to a field of the one selected node or
//! lets it go, and only the fields the node can take are offered.

mod common;

use common::*;
use meldframe_app::{Action, BindField};
use meldframe_ui_rune::bound::Theme;
use serde_json::json;

fn selected(id: &str) -> Rt {
    window_with(nodes(FILE), variables(), &[id], Theme::Dark)
}

fn binds(rt: &Rt, variable: &str) -> Vec<String> {
    ["fill", "radius", "opacity"]
        .into_iter()
        .filter(|f| element(rt, &format!("var-bind@{variable}@{f}")).is_some())
        .map(str::to_owned)
        .collect()
}

#[test]
fn a_colour_offers_the_fill_and_a_number_the_radius_and_the_opacity_of_the_one_selected_node() {
    let rt = selected("r1");
    assert_eq!(binds(&rt, "bg"), ["fill"]);
    assert_eq!(binds(&rt, "round"), ["radius", "opacity"]);
    assert_eq!(
        a11y(&rt, "var-binds@bg")["name"],
        "Bind bg to the selection"
    );
    assert_eq!(a11y(&rt, "var-bind@round@radius")["name"], "Radius");
    assert_eq!(a11y(&rt, "var-bind@round@opacity")["name"], "Opacity");
}

#[test]
fn only_the_fields_the_node_can_take_are_offered_and_nothing_for_no_node_or_several() {
    // Text and an ellipse have no corners to set: the app layer leaves the radius out.
    for node in ["t1", "e1"] {
        let rt = selected(node);
        assert_eq!(binds(&rt, "round"), ["opacity"], "{node}");
        assert_eq!(binds(&rt, "bg"), ["fill"], "{node}");
    }
    let none = window(Theme::Dark);
    assert!(binds(&none, "bg").is_empty() && binds(&none, "round").is_empty());
    assert!(element(&none, "var-binds@bg").is_none());
    let two = window_with(nodes(FILE), variables(), &["r1", "t1"], Theme::Dark);
    assert!(binds(&two, "bg").is_empty() && element(&two, "var-binds@bg").is_none());
}

#[test]
fn a_press_binds_the_field_and_a_second_press_lets_it_go() {
    let mut rt = selected("r1");
    assert!(!has_state(&rt, "var-bind@bg@fill", "checked"));
    click(&mut rt, "var-bind@bg@fill");
    assert_eq!(
        sent_json(&rt),
        [json!({"type": "bindProperty", "id": "r1", "field": "fill", "variable": "bg"})]
    );
    assert!(
        has_state(&rt, "var-bind@bg@fill", "checked"),
        "the field is bound, so the button is on"
    );
    // The bound variable is used once more, and its name is drawn as a bound one (the chip colour).
    assert_eq!(a11y(&rt, "var@bg")["description"], "used 2");
    click(&mut rt, "var-bind@bg@fill");
    assert_eq!(
        sent_json(&rt)[1],
        json!({"type": "bindProperty", "id": "r1", "field": "fill", "variable": null})
    );
    assert!(!has_state(&rt, "var-bind@bg@fill", "checked"));
    assert_eq!(a11y(&rt, "var@bg")["description"], "used 1");
}

#[test]
fn a_binding_made_elsewhere_shows_on_the_button_and_the_keyboard_presses_it() {
    let mut rt = selected("r1");
    act(
        &mut rt,
        Action::BindProperty {
            id: "r1".into(),
            field: BindField::Opacity,
            variable: Some("fade".into()),
        },
    );
    assert!(has_state(&rt, "var-bind@fade@opacity", "checked"));
    assert!(!has_state(&rt, "var-bind@fade@radius", "checked"));
    // Tab to the button and press it with Return and with Space: each asks for the other value.
    rt.state.sent.clear();
    for _ in 0..80 {
        if focused(&rt).and_then(|e| e.key).as_deref() == Some("var-bind@fade@opacity") {
            break;
        }
        press_key(&mut rt, rune::Key::Tab);
    }
    assert_eq!(
        focused(&rt).and_then(|e| e.key).as_deref(),
        Some("var-bind@fade@opacity")
    );
    press_key(&mut rt, rune::Key::Enter);
    assert_eq!(
        sent_json(&rt),
        [json!({"type": "bindProperty", "id": "r1", "field": "opacity", "variable": null})]
    );
}

#[test]
fn the_view_names_the_one_selected_node_and_no_node_for_none_or_several() {
    let app = |select: &[&str]| {
        window_with(nodes(FILE), variables(), select, Theme::Dark)
            .state
            .app
            .state()
            .clone()
    };
    assert_eq!(
        variables_ui_rune::View::of(&app(&["r1"])).target,
        Some("r1")
    );
    assert_eq!(variables_ui_rune::View::of(&app(&[])).target, None);
    assert_eq!(
        variables_ui_rune::View::of(&app(&["r1", "t1"])).target,
        None
    );
}

#[test]
fn a_variable_that_fits_no_field_of_the_node_has_no_group_of_buttons() {
    let mut rt = selected("r1");
    let mut panel = rt.state.app.state().variables.clone();
    for c in &mut panel.collections {
        for v in &mut c.variables {
            v.binds.clear();
        }
    }
    rt.update(|s, _| s.panel_override = Some(panel));
    settle(&mut rt);
    assert!(element(&rt, "var-binds@bg").is_none() && element(&rt, "var-binds@round").is_none());
    assert!(element(&rt, "var@bg").is_some(), "the rows are still there");
}
