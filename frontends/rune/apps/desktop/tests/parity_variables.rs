//! The Variables panel, the mode switch and the bind picker through the editor root's window (E8.3.12, the Rune counterpart of
//! `packages/web-panels/scripts/variables-e2e.mjs`): a node is bound to a variable and the canvas draws the variable's colour, a mode
//! switch redraws it and writes nothing, an edited value redraws it and reaches the server's outbox as one op, a text that is no colour
//! is put back, unbinding keeps the colour as a literal that no longer follows the mode, and the picker opens, narrows, closes and binds.
//! The canvas is read as the shape the painter hands to Rune (`canvas_ui_rune::paint`), not as pixels. Headless on Linux with the real
//! app layer: no server, no GPU and no macOS window.

use canvas_ui_rune::paint;
use meldframe_app::Action;
use rune::shape::Op;
use rune::{Key, KeyEvent, Mods};
use serde_json::{Value, json};
use variables_ui_rune::keys;

#[allow(dead_code)]
mod common;
use common::design::*;
use common::parity::*;

const LIGHT: u32 = 0xff_ff_ff;
const DARK: u32 = 0x10_10_10;

/// The fill of the node `id` as the scene the canvas paints holds it (`0xRRGGBB`), `None` for none.
fn scene_fill(rt: &Rt, id: &str) -> Option<u32> {
    rt.state
        .app()
        .scene()
        .iter()
        .find(|b| b.id == id)
        .and_then(|b| b.fill)
}

/// The colours of the fills the painter makes at the left edge `x` of a box: what the canvas would draw there.
fn drawn_at(rt: &Rt, x: f32) -> Vec<String> {
    let at = |points: Vec<[f32; 2]>| {
        (points.iter().map(|p| p[0]).fold(f32::MAX, f32::min) - x).abs() < 0.01
    };
    paint(&rt.state.app().scene())
        .ops
        .iter()
        .filter_map(|op| match op {
            Op::Fill { points, color } if at(points.clone()) => Some(format!("{color:?}")),
            Op::FillCompound {
                contours, color, ..
            } if at(contours.concat()) => Some(format!("{color:?}")),
            _ => None,
        })
        .collect()
}

/// Whether the focus is on an element inside the one keyed `key` (a field's own key is on its root, the focus is on its editor).
fn focus_in(rt: &Rt, key: &str) -> bool {
    let root = must(rt, key);
    rt.elements()
        .into_iter()
        .find(|e| e.focused)
        .is_some_and(|e| inside(&e, &root))
}

/// Empty a field: its text selected and deleted, which `enter` with no text would not do.
fn clear(rt: &mut Rt, field: &str) {
    enter(rt, field, "x");
    press(rt, Key::Backspace);
}

fn fill_of(rt: &Rt, id: &str) -> Value {
    serde_json::to_value(node(rt, id).expect("the node")).expect("data")["fill"].clone()
}

fn sent(rt: &Rt) -> usize {
    ops(rt).len()
}

fn bound() -> Rt {
    let mut rt = window(&["r1"]);
    click(&mut rt, "var-bind@bg@fill");
    rt
}

#[test]
fn the_panel_lists_the_collection_its_modes_and_the_values_and_the_list_is_capped_above_the_properties()
 {
    let rt = window(&["r1"]);
    assert!(element(&rt, "modes-light").is_some() && element(&rt, "modes-dark").is_some());
    assert_eq!(must(&rt, "modes-light").label.as_deref(), Some("Light"));
    assert_eq!(shown(&rt, &keys::value("bg", "light")), "#ffffff");
    assert_eq!(shown(&rt, &keys::value("round", "light")), "4");
    assert_eq!(must(&rt, "var-count").text.as_deref(), Some("2 of 2"));
    let list = must(&rt, "var-list");
    assert!(
        list.rect[3] <= 192.0 + 1.0,
        "the list is capped: {}",
        list.rect[3]
    );
    let properties = must(&rt, "properties");
    assert!(
        properties.rect[1] >= list.rect[1] + list.rect[3],
        "Properties is below the list, on screen"
    );
}

#[test]
fn binding_the_selected_node_paints_the_variable_and_the_file_holds_the_binding() {
    let mut rt = window(&["r1"]);
    assert_ne!(
        scene_fill(&rt, "r1"),
        Some(LIGHT),
        "not the variable's colour before"
    );
    let before = sent(&rt);
    click(&mut rt, "var-bind@bg@fill");
    assert_eq!(sent(&rt), before + 1, "one op");
    assert_eq!(fill_of(&rt, "r1"), json!({"var": "bg"}));
    assert_eq!(scene_fill(&rt, "r1"), Some(LIGHT));
    assert_eq!(
        drawn_at(&rt, 10.5).len(),
        1,
        "the painter makes one fill at the node's left edge"
    );
    assert!(
        has_pressed(&rt, "var-bind@bg@fill"),
        "the button is pressed"
    );
}

fn has_pressed(rt: &Rt, key: &str) -> bool {
    fn find(n: &Value, key: &str) -> Option<Value> {
        if n["key"] == key {
            return Some(n.clone());
        }
        n["children"].as_array()?.iter().find_map(|c| find(c, key))
    }
    find(&rt.accessibility_json(), key)
        .unwrap_or_else(|| panic!("no accessibility node keyed {key}"))["states"]
        .as_array()
        .is_some_and(|s| s.iter().any(|v| v == "checked" || v == "pressed"))
}

#[test]
fn switching_to_dark_redraws_the_node_and_writes_nothing_and_back() {
    let mut rt = bound();
    let light = drawn_at(&rt, 10.5);
    let before = sent(&rt);
    click(&mut rt, "modes-dark");
    assert_eq!(
        scene_fill(&rt, "r1"),
        Some(DARK),
        "the dark colour is in the scene"
    );
    let dark = drawn_at(&rt, 10.5);
    assert_ne!(dark, light, "the painter draws another colour");
    assert_eq!(sent(&rt), before, "no op was sent");
    click(&mut rt, "modes-light");
    assert_eq!(scene_fill(&rt, "r1"), Some(LIGHT));
    assert_eq!(drawn_at(&rt, 10.5), light, "and back to the first");
    assert_eq!(sent(&rt), before);
}

#[test]
fn editing_the_value_of_a_mode_redraws_the_node_as_one_op_and_a_text_that_is_no_colour_is_put_back()
{
    let mut rt = bound();
    click(&mut rt, "modes-dark");
    let field = keys::value("bg", "dark");
    let before = sent(&rt);
    enter(&mut rt, &field, "#336699");
    press(&mut rt, Key::Enter);
    assert_eq!(sent(&rt), before + 1, "one op");
    assert_eq!(scene_fill(&rt, "r1"), Some(0x33_66_99));
    click(&mut rt, "modes-light");
    assert_eq!(
        shown(&rt, &keys::value("bg", "light")),
        "#ffffff",
        "the other mode stays"
    );
    click(&mut rt, "modes-dark");
    enter(&mut rt, &field, "not a colour");
    press(&mut rt, Key::Enter);
    assert_eq!(sent(&rt), before + 1, "nothing more was sent");
    assert_eq!(
        shown(&rt, &field),
        "#336699",
        "the field shows the stored value again"
    );
}

#[test]
fn the_search_narrows_the_list_and_says_so() {
    let mut rt = window(&["r1"]);
    enter(&mut rt, "var-search", "zzz");
    assert_eq!(must(&rt, "var-count").text.as_deref(), Some("0 of 2"));
    assert!(element(&rt, &keys::value("bg", "light")).is_none());
    enter(&mut rt, "var-search", "BG");
    assert_eq!(must(&rt, "var-count").text.as_deref(), Some("1 of 2"));
    assert!(element(&rt, &keys::value("bg", "light")).is_some());
    clear(&mut rt, "var-search");
    assert_eq!(must(&rt, "var-count").text.as_deref(), Some("2 of 2"));
}

#[test]
fn unbinding_keeps_the_colour_on_view_as_a_literal_that_no_longer_follows_the_mode() {
    let mut rt = bound();
    click(&mut rt, "modes-dark");
    click(&mut rt, "var-bind@bg@fill");
    assert_eq!(
        fill_of(&rt, "r1"),
        json!("#101010"),
        "the literal is the colour the mode showed"
    );
    click(&mut rt, "modes-light");
    assert_eq!(
        scene_fill(&rt, "r1"),
        Some(DARK),
        "the literal does not follow the mode"
    );
}

fn rows(rt: &Rt) -> Vec<String> {
    all_keys(rt)
        .into_iter()
        .filter(|k| k.starts_with("picker-row-"))
        .collect()
}

#[test]
fn the_picker_opens_takes_the_focus_into_its_search_and_lists_the_variables_of_the_field() {
    let mut rt = window(&["r1"]);
    click(&mut rt, "prop-fill-bind");
    assert!(rt.state.app().state().picker.is_some());
    assert!(focus_in(&rt, "prop-picker-query"));
    assert_eq!(
        rows(&rt),
        ["picker-row-bg"],
        "only the colours are offered for a fill"
    );
    assert!(element(&rt, "picker-row-no-such-variable").is_none());
    press(&mut rt, Key::Escape);
    assert!(
        element(&rt, "picker").is_none(),
        "Escape from the search closes it"
    );
    assert!(rt.state.app().state().picker.is_none());
    // From the keyboard, as the legacy script does.
    tab_to(&mut rt, "prop-fill-bind");
    press(&mut rt, Key::Enter);
    assert!(element(&rt, "picker").is_some());
    assert!(focus_in(&rt, "prop-picker-query"));
    press(&mut rt, Key::Escape);
    assert!(element(&rt, "picker").is_none());
}

#[test]
fn the_search_of_the_picker_narrows_the_rows_and_a_letter_typed_in_it_is_text_and_not_a_tool() {
    let mut rt = window(&["r1"]);
    click(&mut rt, "prop-fill-bind");
    enter(&mut rt, "prop-picker-query", "zzz");
    // Where the web copy narrows on each key, this one narrows on Return or on leaving the field (the panel's own note on its difference).
    assert_eq!(
        rows(&rt),
        ["picker-row-bg"],
        "typing alone narrows nothing yet"
    );
    press(&mut rt, Key::Enter);
    assert!(rows(&rt).is_empty());
    assert!(element(&rt, "picker-empty").is_some());
    assert_eq!(
        must(&rt, "picker-empty").text.as_deref(),
        Some("No variable matches the search.")
    );
    enter(&mut rt, "prop-picker-query", "r");
    press(&mut rt, Key::Enter);
    assert_eq!(shown(&rt, "prop-picker-query"), "r");
    assert_eq!(
        rt.state.app().state().tool,
        meldframe_app::Tool::Select,
        "r is text in the field and not the Rectangle tool"
    );
    clear(&mut rt, "prop-picker-query");
    press(&mut rt, Key::Enter);
    assert_eq!(rows(&rt), ["picker-row-bg"]);
}

#[test]
fn a_press_outside_closes_the_picker_and_a_row_binds_the_field_closes_it_and_the_chip_lets_it_go() {
    let mut rt = window(&["r1"]);
    click(&mut rt, "prop-fill-bind");
    // A press on the canvas, away from every box, is a press outside.
    let (x, y) = on_window(&rt, (700.0, 500.0));
    rt.pointer_down(x, y);
    rt.pointer_up(x, y);
    settle(&mut rt);
    assert!(
        element(&rt, "picker").is_none(),
        "the press outside closed it"
    );
    click(&mut rt, "prop-fill-bind");
    let before = sent(&rt);
    click(&mut rt, "picker-row-bg");
    assert!(element(&rt, "picker").is_none(), "a bind closes it");
    assert_eq!(sent(&rt), before + 1);
    assert_eq!(fill_of(&rt, "r1"), json!({"var": "bg"}));
    assert!(
        element(&rt, "prop-fill-bound").is_some(),
        "the chip of the variable"
    );
    click(&mut rt, "prop-fill-detach");
    assert!(
        element(&rt, "prop-fill-bind").is_some(),
        "a plain field again"
    );
    assert!(element(&rt, "prop-fill-bound").is_none());
}

/// Shift and Tab.
fn shift_tab(rt: &mut Rt) {
    rt.key(KeyEvent {
        key: Key::Tab,
        mods: Mods {
            shift: true,
            ..Mods::default()
        },
    });
    settle(rt);
}

/// As the web picker does, Tab stays inside the open picker: from the search to the row, to the Close button of its header and round
/// to the search again, and Shift+Tab goes back the same way. The picker stays open and the page under it takes no focus.
#[test]
fn tab_stays_inside_the_open_picker() {
    let mut rt = window(&["r1"]);
    click(&mut rt, "prop-fill-bind");
    assert!(focus_in(&rt, "prop-picker-query"));
    let mut seen = Vec::new();
    for _ in 0..6 {
        press(&mut rt, Key::Tab);
        assert!(element(&rt, "picker").is_some(), "the picker is still open");
        let now = focused(&rt).expect("a focus");
        assert!(
            focus_in(&rt, "picker") || now == "close",
            "Tab left the picker for {now}"
        );
        seen.push(now);
    }
    assert!(seen.contains(&"picker-row-bg".to_owned()), "{seen:?}");
    assert!(seen.contains(&"close".to_owned()), "{seen:?}");
    assert!(
        seen.iter().filter(|k| *k == "picker-row-bg").count() >= 2,
        "the order comes round: {seen:?}"
    );
    shift_tab(&mut rt);
    assert!(element(&rt, "picker").is_some());
    assert_ne!(focused(&rt).as_deref(), Some("layers-toggle"));
}

/// As in the web copy, the focus goes back to the button that opened a picker, whichever of the three bind buttons of the Appearance
/// section it was. Rune gives the focus back to the trigger of a popover by its key, and the three popovers had one key.
#[test]
fn after_a_picker_closes_the_focus_is_on_the_button_that_opened_it() {
    for opener in ["prop-fill-bind", "prop-radius-bind", "prop-opacity-bind"] {
        let mut rt = window(&["r1"]);
        click(&mut rt, opener);
        press(&mut rt, Key::Escape);
        assert_eq!(focused(&rt).as_deref(), Some(opener), "{opener}: Escape");
    }
}

/// As the web copy's, the picker is 8 points under its button with its end edge on the button's, for each of the three buttons.
#[test]
fn the_picker_is_placed_8_points_under_its_button_with_its_end_on_the_buttons() {
    for (opener, surface) in [
        ("prop-fill-bind", "bind-popover-fill-content"),
        ("prop-radius-bind", "bind-popover-radius-content"),
        ("prop-opacity-bind", "bind-popover-opacity-content"),
    ] {
        let mut rt = window(&["r1"]);
        click(&mut rt, opener);
        let trigger = must(&rt, opener);
        // The surface of the popover, which has the title row and the body of the picker in it.
        let picker = must(&rt, surface);
        let gap = picker.rect[1] - (trigger.rect[1] + trigger.rect[3]);
        let aligned = (picker.rect[0] + picker.rect[2]) - (trigger.rect[0] + trigger.rect[2]);
        assert!((gap - 8.0).abs() <= 1.5, "{opener}: {gap} points under");
        assert!(aligned.abs() <= 1.5, "{opener}: end edges {aligned} apart");
    }
}

#[test]
fn an_action_that_binds_from_elsewhere_is_followed_by_the_panel_and_the_canvas() {
    let mut rt = window(&["r1"]);
    act(
        &mut rt,
        vec![Action::BindProperty {
            id: "r1".into(),
            field: meldframe_app::BindField::Fill,
            variable: Some("bg".into()),
        }],
    );
    assert_eq!(scene_fill(&rt, "r1"), Some(LIGHT));
    assert!(has_pressed(&rt, "var-bind@bg@fill"));
}
