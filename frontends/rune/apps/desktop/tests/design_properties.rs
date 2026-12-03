//! The Properties panel in the editor root's right card (E8.3.3, E8.3.4), through Rune's headless runtime and the real app layer: the
//! panel is drawn for a selected node, what is typed in a field and committed reaches the app layer as one op, the bind picker opens
//! from its button and closes with Escape and the focus goes back, and a change another actor makes shows in the field. The panel's own
//! rules (every field, every section, the keys and names) are `properties-ui-rune`'s tests; this holds that the shell mounts it, keeps
//! its fields in step and takes no key from a field. Headless on Linux: no macOS window, no GPU and no screen reader.

use meldframe_app::{Action, RightTab};
use meldframe_desktop::State;
use meldframe_protocol::NodePatch;
use rune::Key;
use serde_json::{Value, json};

#[allow(dead_code)]
mod common;
use common::design::*;

/// The `typed` action of a property field, as the app layer reads it.
fn typed(id: &str, field: Value, text: &str) -> Action {
    serde_json::from_value(
        json!({"type": "typed", "entry": {"type": "property", "id": id, "field": field, "text": text}}),
    )
    .expect("an action")
}

fn json_of(commands: &[meldframe_protocol::Command]) -> Vec<Value> {
    commands
        .iter()
        .map(|c| serde_json::to_value(c).expect("a command is data"))
        .collect()
}

fn selection(rt: &Rt) -> Vec<String> {
    rt.state.app().state().selection.clone()
}

#[test]
fn a_selected_rectangle_has_its_properties_in_the_right_card_and_nothing_selected_has_the_empty_state()
 {
    let mut rt = window(&["r1"]);
    let card = must(&rt, "right-card");
    let panel = must(&rt, "properties");
    assert!(inside(&panel, &card), "the panel is in the right card");
    for key in ["prop-name", "prop-x", "prop-y", "prop-w", "prop-h"] {
        assert!(
            inside(&must(&rt, key), &card),
            "{key} is a field of the panel, in the card"
        );
    }
    assert_eq!(shown(&rt, "prop-name"), "Box");
    assert_eq!(shown(&rt, "prop-w"), "100");
    assert!(element(&rt, "properties-empty").is_none());

    act(&mut rt, vec![Action::ClearSelection {}]);
    assert!(
        inside(&must(&rt, "properties-empty"), &card),
        "no node: the empty state is the panel's own words"
    );
    assert!(element(&rt, "prop-w").is_none());

    act(
        &mut rt,
        vec![Action::Select {
            ids: vec!["r1".into(), "r2".into()],
        }],
    );
    assert!(
        element(&rt, "properties-empty").is_some() && element(&rt, "prop-w").is_none(),
        "two nodes are not one node's properties"
    );
}

#[test]
fn the_panel_is_drawn_on_the_design_tab_of_an_open_card_only() {
    let mut rt = window(&["r1"]);
    assert!(element(&rt, "properties").is_some());
    act(
        &mut rt,
        vec![Action::Activity {
            op: meldframe_app::ActivityOp::SetTab {
                tab: RightTab::Activity,
            },
        }],
    );
    assert!(
        element(&rt, "properties").is_none() && element(&rt, "design-panel").is_none(),
        "the Activity tab draws its own body"
    );
    act(
        &mut rt,
        vec![Action::Activity {
            op: meldframe_app::ActivityOp::SetTab {
                tab: RightTab::Design,
            },
        }],
    );
    assert!(element(&rt, "properties").is_some());
    click(&mut rt, "right-toggle");
    assert!(
        element(&rt, "right-card").is_none() && element(&rt, "properties").is_none(),
        "a folded card draws no panel"
    );
    click(&mut rt, "right-toggle");
    assert!(element(&rt, "properties").is_some(), "and it comes back");
}

#[test]
fn a_number_typed_in_a_field_and_committed_is_one_op_that_the_app_layer_makes_of_the_same_text() {
    let mut rt = window(&["r1"]);
    let before = ops(&rt).len();
    enter(&mut rt, "prop-w", "120");
    assert_eq!(ops(&rt).len(), before, "typing sends nothing");
    press(&mut rt, Key::Enter);
    // What the app layer makes of the text, asked of an app layer of its own.
    let mut reference = state(vec!["r1".into()]);
    let start = ops_of(&reference).len();
    reference.act(typed("r1", json!({"type": "w"}), "120"));
    let want = json_of(&ops_of(&reference)[start..]);
    assert_eq!(want.len(), 1, "the reference is one op");
    assert_eq!(
        json_of(&ops(&rt)[before..]),
        want,
        "the shell sent the one op the app layer makes of the text"
    );
    let width = |s: &State| {
        s.app()
            .nodes()
            .iter()
            .find(|n| n.id == "r1")
            .map(|n| n.w)
            .expect("the node")
    };
    assert_eq!(width(&rt.state), width(&reference));
    assert_eq!(width(&rt.state), 120.0);
    assert_eq!(shown(&rt, "prop-w"), "120");
    assert_eq!(selection(&rt), ["r1"], "the commit selected nothing else");
}

#[test]
fn a_text_the_app_layer_refuses_is_put_back_in_the_field_and_sends_no_op() {
    let mut rt = window(&["r1"]);
    let before = ops(&rt).len();
    enter(&mut rt, "prop-w", "wide");
    press(&mut rt, Key::Enter);
    assert_eq!(ops(&rt).len(), before, "nothing the app layer can use");
    assert_eq!(
        shown(&rt, "prop-w"),
        "100",
        "the field shows the file's value"
    );
}

#[test]
fn what_another_actor_changed_shows_in_the_field_even_while_a_text_is_being_typed_in_it() {
    let mut rt = window(&["r1"]);
    enter(&mut rt, "prop-w", "99");
    assert_eq!(shown(&rt, "prop-w"), "99", "an uncommitted draft");
    act(
        &mut rt,
        vec![from_another_actor(
            1,
            patch(
                "r1",
                NodePatch {
                    w: Some(321.0),
                    name: Some("Card".into()),
                    ..NodePatch::default()
                },
            ),
        )],
    );
    assert_eq!(
        shown(&rt, "prop-w"),
        "321",
        "the open field follows the file"
    );
    assert_eq!(shown(&rt, "prop-name"), "Card");
}

#[test]
fn a_field_that_has_the_focus_takes_the_keys_typed_in_it_and_the_editor_gets_none() {
    // What this proves is Rune's: a focused text field takes Delete, Backspace, the arrows and the letters before the window's
    // `on_key` hears them, so none reaches the app layer. The shell does not tell the app layer that such a field has the focus (it
    // says `Control`), so were one to arrive, Delete would be the editor's: the control below shows the key is one the editor answers.
    let mut rt = window(&["r1"]);
    enter(&mut rt, "prop-name", "v");
    for key in [
        Key::Text("r".into()),
        Key::Backspace,
        Key::Backspace,
        Key::Delete,
        Key::Left,
        Key::Right,
        Key::Up,
        Key::Down,
    ] {
        press(&mut rt, key);
    }
    let app = rt.state.app().state();
    assert_eq!(app.selection, ["r1"]);
    assert!(
        rt.state.app().nodes().iter().any(|n| n.id == "r1"),
        "Delete in a field deleted no node"
    );
    assert_eq!(
        app.tool,
        meldframe_app::Tool::Select,
        "a letter in a field chose no tool"
    );
    let x = rt
        .state
        .app()
        .nodes()
        .iter()
        .find(|n| n.id == "r1")
        .map(|n| n.x);
    assert_eq!(x, Some(10.5), "an arrow in a field moved no node");
    // The control: the same Delete with the focus on the page is the editor's and removes the node, so the test can tell.
    let mut page = window(&["r1"]);
    press(&mut page, Key::Delete);
    assert!(
        !page.state.app().nodes().iter().any(|n| n.id == "r1"),
        "Delete with no focus deletes the selected node"
    );
}

#[test]
fn the_bind_picker_opens_from_its_button_and_closes_with_escape_and_the_focus_goes_back() {
    let mut rt = window(&["r1"]);
    assert!(element(&rt, "picker").is_none());
    click(&mut rt, "prop-opacity-bind");
    assert!(element(&rt, "picker").is_some(), "the popover is there");
    assert!(
        rt.state.app().state().picker.is_some(),
        "and the app layer says it is open"
    );
    press(&mut rt, Key::Escape);
    assert!(element(&rt, "picker").is_none(), "Escape closed it");
    assert!(rt.state.app().state().picker.is_none());
    assert_eq!(
        focused(&rt).as_deref(),
        Some("prop-opacity-bind"),
        "the focus is on the button that opened it"
    );
}

#[test]
fn the_panels_keys_are_the_keys_the_crate_defines_for_each_section() {
    let rt = window(&["row"]);
    let all = all_keys(&rt);
    // A frame with a layout has the Layout section; the keys are those of `properties-ui-rune`, which its goldens pin.
    for key in [
        "properties",
        "prop-name",
        "prop-gap",
        "prop-padding",
        "prop-opacity",
        "prop-opacity-bind",
        "prop-radius",
    ] {
        assert!(all.iter().any(|k| k == key), "no element keyed {key}");
    }
}
