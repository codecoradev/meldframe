//! The keyboard on the panel (E8.3.4): the Tab order over the controls of each section, the arrow keys on a segmented control, Space
//! on a switch, and that a disabled field is left out of the order. The commit and cancel of a field are `tests/typed.rs`.

mod common;

use common::*;
use meldframe_ui_rune::bound::Theme;
use rune::Key;
use serde_json::json;

fn focus_key(rt: &Rt) -> String {
    let e = focused(rt).expect("something has the focus");
    // An editor is named by its field: the focus of a field is on its `input`, under the root keyed `prop-<field>`.
    if e.key.as_deref() == Some("input") {
        let root = rt
            .elements()
            .into_iter()
            .filter(|r| r.key.as_deref().is_some_and(|k| k.starts_with("prop-")))
            .filter(|r| e.path.starts_with(&format!("{}/", r.path)))
            .max_by_key(|r| r.path.len())
            .expect("a field root");
        return root.key.unwrap();
    }
    e.key.unwrap_or_default()
}

/// The keys the focus visits with Tab, from the first control, for `n` presses.
fn tab_order(rt: &mut Rt, n: usize) -> Vec<String> {
    let mut order = Vec::new();
    for _ in 0..n {
        press_key(rt, Key::Tab);
        order.push(focus_key(rt));
    }
    order
}

#[test]
fn tab_visits_the_fields_and_the_chosen_segment_of_each_control_in_the_order_of_the_sections() {
    let mut rt = window(nodes(FILE), &["row"], Theme::Dark);
    // Name, Position, Size and its two sizings, then the Layout section: only the chosen segment of a group is a stop.
    let want = [
        "prop-name",
        "prop-x",
        "prop-y",
        "prop-w",
        "prop-h",
        "prop-sw-fixed",
        "prop-sh-fixed",
        "prop-layout-row",
        "prop-gap",
        "prop-padding",
        "prop-padding-top",
        "prop-padding-right",
        "prop-padding-bottom",
        "prop-padding-left",
        "prop-align-center",
        "prop-justify-between",
    ];
    assert_eq!(tab_order(&mut rt, want.len()), want);
}

#[test]
fn the_arrow_keys_move_the_choice_and_the_focus_together_one_action_for_each() {
    let mut rt = window(nodes(FILE), &["row"], Theme::Dark);
    click(&mut rt, "prop-layout-row");
    press_key(&mut rt, Key::Right);
    assert_eq!(focus_key(&rt), "prop-layout-column");
    assert!(checked(&rt, "prop-layout-column"));
    press_key(&mut rt, Key::Left);
    press_key(&mut rt, Key::Left);
    assert_eq!(focus_key(&rt), "prop-layout-free");
    assert!(checked(&rt, "prop-layout-free"));
    let sent: Vec<_> = sent_json(&rt)
        .into_iter()
        .map(|a| a["property"]["value"].clone())
        .collect();
    assert_eq!(sent, [json!("column"), json!("row"), json!("none")]);
}

#[test]
fn home_and_end_move_the_choice_to_the_first_and_the_last_segment() {
    let mut rt = window(nodes(FILE), &["row"], Theme::Dark);
    click(&mut rt, "prop-justify-between");
    press_key(&mut rt, Key::Home);
    assert_eq!(focus_key(&rt), "prop-justify-start");
    assert!(checked(&rt, "prop-justify-start"));
    press_key(&mut rt, Key::End);
    assert_eq!(focus_key(&rt), "prop-justify-between");
    assert!(checked(&rt, "prop-justify-between"));
}

#[test]
fn space_on_the_chosen_segment_sends_nothing_and_space_toggles_the_switch_and_return_does_not() {
    let mut rt = window(nodes(FILE), &["kid"], Theme::Dark);
    let mut at_switch = false;
    for _ in 0..24 {
        press_key(&mut rt, Key::Tab);
        if focus_key(&rt) == "prop-sh-fixed" {
            press_key(&mut rt, Key::Text(" ".into()));
            assert!(
                rt.state.sent.is_empty(),
                "the choice the node has is no action"
            );
        }
        if focus_key(&rt) == "prop-absolute" {
            at_switch = true;
            break;
        }
    }
    assert!(at_switch, "the switch is in the Tab order");
    press_key(&mut rt, Key::Enter);
    assert!(rt.state.sent.is_empty(), "Return does not toggle a switch");
    press_key(&mut rt, Key::Text(" ".into()));
    assert!(rt.state.app.state().properties.as_ref().unwrap().absolute);
    assert_eq!(rt.state.sent.len(), 1);
}
