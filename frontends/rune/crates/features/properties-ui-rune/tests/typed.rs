//! Typed text and the choices of the panel against the real app layer (E8.3.4, seam: app layer typed text): what a field sends, what
//! the app layer makes of it and what the field shows afterwards. Typed text is sent only as `Action::Typed`; the parse, the range and
//! the decision that nothing changes are the app layer's, so the panel's tests go through `App`, not through a copy of its rules.

mod common;

use common::*;
use meldframe_app::{Action, Event};
use meldframe_ui_rune::bound::Theme;
use rune::Key;
use serde_json::{Value, json};

fn rt(select: &[&str]) -> Rt {
    window(nodes(FILE), select, Theme::Dark)
}

fn typed(id: &str, field: Value, text: &str) -> Value {
    json!({"type": "typed", "entry": {"type": "property", "id": id, "field": field, "text": text}})
}

/// Type `text` over the field and commit it with Return.
fn commit(rt: &mut Rt, field: &str, text: &str) {
    enter(rt, field, text);
    press_key(rt, Key::Enter);
}

fn refusals(rt: &mut Rt) -> Vec<String> {
    rt.state
        .app
        .take_events()
        .into_iter()
        .filter_map(|e| match e {
            Event::Refused { code } => Some(code),
            _ => None,
        })
        .collect()
}

#[test]
fn every_field_of_the_first_sections_sends_what_was_typed_as_a_typed_action_and_nothing_else() {
    // The field key, the node it is in, the field of the app layer and the text: one commit each, one action each.
    let table: [(&str, &str, Value, &str); 11] = [
        ("name", "r1", json!({"type": "name"}), "Card"),
        ("x", "r1", json!({"type": "x"}), "12"),
        ("y", "r1", json!({"type": "y"}), "-3.5"),
        ("w", "r1", json!({"type": "w"}), "120"),
        ("h", "r1", json!({"type": "h"}), "60"),
        ("gap", "row", json!({"type": "gap"}), "10"),
        ("padding", "row", json!({"type": "paddingAll"}), "6"),
        (
            "padding-top",
            "row",
            json!({"type": "padding", "side": "top"}),
            "1",
        ),
        (
            "padding-right",
            "row",
            json!({"type": "padding", "side": "right"}),
            "2",
        ),
        (
            "padding-bottom",
            "row",
            json!({"type": "padding", "side": "bottom"}),
            "3",
        ),
        (
            "padding-left",
            "row",
            json!({"type": "padding", "side": "left"}),
            "5",
        ),
    ];
    for (field, node, app_field, text) in table {
        let mut rt = rt(&[node]);
        commit(&mut rt, field, text);
        assert_eq!(
            sent_json(&rt),
            [typed(node, app_field, text)],
            "{field}: exactly one typed action"
        );
    }
}

#[test]
fn a_typed_number_the_app_layer_takes_is_the_value_of_the_node_and_the_field_shows_its_form() {
    let mut rt = rt(&["r1"]);
    commit(&mut rt, "x", " 12.0 ");
    let p = rt.state.app.state().properties.clone().unwrap();
    assert_eq!(p.x, 12.0);
    assert_eq!(
        shown(&rt, "x"),
        "12",
        "the field shows the app layer's form of what it took"
    );
    assert!(rt.state.app.state().history.can_undo, "one undo step");
}

#[test]
fn a_text_the_app_layer_refuses_puts_the_value_back_and_is_not_asked_again_on_leaving() {
    let mut rt = rt(&["r1"]);
    commit(&mut rt, "w", "abc");
    assert_eq!(refusals(&mut rt), ["invalid_value"]);
    assert_eq!(shown(&rt, "w"), "100", "the value the node has");
    assert_eq!(rt.state.app.state().properties.as_ref().unwrap().w, 100.0);
    press_key(&mut rt, Key::Tab);
    assert_eq!(
        rt.state.sent.len(),
        1,
        "leaving the field commits nothing more"
    );
    // The range is the app layer's: 0 is under the least size.
    commit(&mut rt, "h", "0");
    assert_eq!(refusals(&mut rt), ["invalid_value"]);
    assert_eq!(
        shown(&rt, "h"),
        "50.26",
        "the field shows two decimals, as the web's does"
    );
}

#[test]
fn the_value_the_field_has_and_an_empty_text_are_sent_and_change_nothing() {
    let mut rt = rt(&["r1"]);
    // The app layer decides there is nothing to do (`Typed::Nothing`): no step, no refusal, and the field is as it was.
    commit(&mut rt, "x", "10.50");
    commit(&mut rt, "y", "");
    assert!(refusals(&mut rt).is_empty());
    assert!(!rt.state.app.state().history.can_undo);
    assert_eq!(
        (shown(&rt, "x"), shown(&rt, "y")),
        ("10.5".into(), "20".into())
    );
}

#[test]
fn leaving_an_edited_field_commits_it_once() {
    let mut rt = rt(&["r1"]);
    enter(&mut rt, "x", "33");
    press_key(&mut rt, Key::Tab);
    assert_eq!(sent_json(&rt), [typed("r1", json!({"type": "x"}), "33")]);
    assert_eq!(shown(&rt, "x"), "33");
    // Round the panel to the field again and out: the edit now equals the value, so nothing is sent.
    click(&mut rt, "prop-x");
    press_key(&mut rt, Key::Tab);
    assert_eq!(rt.state.sent.len(), 1);
}

#[test]
fn escape_puts_the_value_back_and_nothing_is_sent() {
    let mut rt = rt(&["r1"]);
    enter(&mut rt, "x", "77");
    assert_eq!(shown(&rt, "x"), "77");
    press_key(&mut rt, Key::Escape);
    assert_eq!(shown(&rt, "x"), "10.5");
    press_key(&mut rt, Key::Tab);
    assert!(
        rt.state.sent.is_empty(),
        "a cancel is never followed by a commit"
    );
}

#[test]
fn a_change_from_elsewhere_shows_in_the_field() {
    let mut rt = rt(&["r1"]);
    // Another actor (here a typed action from outside the panel) moves the node.
    act(
        &mut rt,
        Action::Typed {
            entry: meldframe_app::TypedText::Property {
                id: "r1".into(),
                field: meldframe_app::TextField::X {},
                text: "64".into(),
            },
        },
    );
    assert_eq!(shown(&rt, "x"), "64");
    act(&mut rt, Action::Undo {});
    assert_eq!(shown(&rt, "x"), "10.5", "an undo shows too");
}

#[test]
fn a_draft_does_not_follow_the_selection_to_another_node() {
    let mut rt = rt(&["r1"]);
    enter(&mut rt, "x", "99");
    act(
        &mut rt,
        Action::Select {
            ids: vec!["t1".into()],
        },
    );
    assert_eq!(shown(&rt, "x"), "400", "the text node's own x");
    // Nothing is sent for the draft left on the first node, not even when focus leaves.
    press_key(&mut rt, Key::Tab);
    assert!(
        rt.state
            .sent
            .iter()
            .all(|a| !matches!(a, Action::Typed { .. })),
        "{:?}",
        rt.state.sent
    );
    act(
        &mut rt,
        Action::Select {
            ids: vec!["r1".into()],
        },
    );
    assert_eq!(
        shown(&rt, "x"),
        "10.5",
        "and the first node shows its own value again"
    );
}

#[test]
fn a_draft_does_not_follow_the_selection_to_a_node_that_has_the_same_value() {
    // The twin has the same x as the first rectangle, so the app layer's text does not change with the selection: only the
    // node tells the panel that the draft is another node's.
    let mut rt = rt(&["r1"]);
    enter(&mut rt, "x", "99");
    act(
        &mut rt,
        Action::Select {
            ids: vec!["r2".into()],
        },
    );
    assert_eq!(shown(&rt, "x"), "10.5");
    press_key(&mut rt, Key::Tab);
    assert!(
        rt.state
            .sent
            .iter()
            .all(|a| !matches!(a, Action::Typed { .. })),
        "{:?}",
        rt.state.sent
    );
}

#[test]
fn a_press_on_a_segment_sends_the_choice_and_one_on_the_chosen_segment_sends_nothing() {
    let mut rt = rt(&["row"]);
    assert!(checked(&rt, "prop-layout-row"));
    click(&mut rt, "prop-layout-row");
    assert!(
        rt.state.sent.is_empty(),
        "the value the node has is no action"
    );
    click(&mut rt, "prop-layout-column");
    assert_eq!(
        sent_json(&rt),
        [
            json!({"type": "setProperty", "id": "row", "property": {"property": "layout", "value": "column"}})
        ]
    );
    assert!(checked(&rt, "prop-layout-column") && !checked(&rt, "prop-layout-row"));
    assert_eq!(
        rt.state.app.state().properties.as_ref().unwrap().layout,
        meldframe_protocol::LayoutMode::Column
    );
    click(&mut rt, "prop-justify-end");
    click(&mut rt, "prop-align-start");
    click(&mut rt, "prop-sw-fill");
    click(&mut rt, "prop-sh-hug");
    let sent = sent_json(&rt);
    assert_eq!(
        sent[1]["property"],
        json!({"property": "justify", "value": "end"})
    );
    assert_eq!(
        sent[2]["property"],
        json!({"property": "align", "value": "start"})
    );
    assert_eq!(
        sent[3]["property"],
        json!({"property": "sizing", "value": {"axis": "width", "mode": "fill"}})
    );
    assert_eq!(
        sent[4]["property"],
        json!({"property": "sizing", "value": {"axis": "height", "mode": "hug"}})
    );
}

#[test]
fn the_position_of_a_flow_child_takes_no_edit_while_the_layout_decides_it() {
    let mut rt = window_laid(nodes(FILE), &["kid"], Theme::Dark);
    for f in ["x", "y"] {
        let e = input(&rt, f);
        assert!(!e.focusable, "{f}: a disabled field takes no focus");
        click(&mut rt, &format!("prop-{f}"));
        type_text(&mut rt, "5");
    }
    press_key(&mut rt, Key::Enter);
    assert!(
        rt.state.sent.is_empty(),
        "nothing is sent: {:?}",
        rt.state.sent
    );
    assert_eq!(shown(&rt, "x"), "4");
}
