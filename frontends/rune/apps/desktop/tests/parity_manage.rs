//! The manage view of the Variables section through the editor root's window (E8.3.12, the Rune counterpart of
//! `packages/web-variables/scripts/manage-e2e.mjs`): a name checked in its field before anything is sent, a collection, a mode and a
//! variable added, a variable renamed (one op, one undo, the binding stays, the focus goes back), the question before a removal with
//! Cancel and Detach and one undo of a detach, and a variable another actor removes while its field is open. The crate's own tests
//! (`variables-ui-rune/tests/manage*.rs`) ask the same of the view in a window of its own; this holds them through the shell's window.
//! Headless on Linux with the real app layer: no server and no macOS window.

use meldframe_app::{Action, BindField};
use meldframe_protocol::Command;
use rune::Key;
use serde_json::{Value, json};
use variables_ui_rune::keys;

#[allow(dead_code)]
mod common;
use common::design::*;
use common::parity::*;

fn opened() -> Rt {
    let mut rt = window(&["r1"]);
    click(&mut rt, "var-manage");
    rt
}

fn bound() -> Rt {
    let mut rt = window(&["r1"]);
    act(
        &mut rt,
        vec![Action::BindProperty {
            id: "r1".into(),
            field: BindField::Fill,
            variable: Some("bg".into()),
        }],
    );
    click(&mut rt, "var-manage");
    rt
}

fn json_of(commands: &[Command]) -> Vec<Value> {
    commands
        .iter()
        .map(|c| serde_json::to_value(c).expect("data"))
        .collect()
}

/// The words of every element under `key`.
fn words(rt: &Rt, key: &str) -> Vec<String> {
    let root = must(rt, key).path;
    rt.elements()
        .into_iter()
        .filter(|e| e.path.starts_with(&format!("{root}/")))
        .filter_map(|e| e.text)
        .collect()
}

fn anywhere(rt: &Rt, words: &str) -> bool {
    rt.elements()
        .iter()
        .any(|e| e.text.as_deref() == Some(words))
}

/// Press the element keyed `key` that lies under the one keyed `scope`.
#[track_caller]
fn click_under(rt: &mut Rt, scope: &str, key: &str) {
    let root = must(rt, scope).path;
    let e = rt
        .elements()
        .into_iter()
        .find(|e| e.key.as_deref() == Some(key) && e.path.starts_with(&format!("{root}/")))
        .unwrap_or_else(|| panic!("no {key} under {scope}"));
    let (x, y) = (e.rect[0] + e.rect[2] / 2.0, e.rect[1] + e.rect[3] / 2.0);
    rt.pointer_down(x, y);
    rt.pointer_up(x, y);
    settle(rt);
}

fn clear(rt: &mut Rt, field: &str) {
    enter(rt, field, "x");
    press(rt, Key::Backspace);
}

fn name_of(rt: &Rt, id: &str) -> Option<String> {
    rt.state.app().vars().variable(id).map(|v| v.name.clone())
}

fn fill_of(rt: &Rt, id: &str) -> Value {
    serde_json::to_value(node(rt, id).expect("the node")).expect("data")["fill"].clone()
}

#[test]
fn the_manage_button_opens_the_view_with_the_focus_inside_it_and_escape_closes_it_and_the_focus_goes_back()
 {
    let mut rt = window(&["r1"]);
    assert!(element(&rt, "manage").is_none());
    click(&mut rt, "var-manage");
    let dialog = must(&rt, "manage-dialog-dialog");
    assert!(rt.state.app().state().manage.open);
    assert!(
        rt.elements()
            .into_iter()
            .find(|e| e.focused)
            .is_some_and(|e| inside(&e, &dialog)),
        "the focus is inside the dialog (on its Close button, the first stop)"
    );
    assert_eq!(focused(&rt).as_deref(), Some("close"));
    // The page under it is inert: a click on the canvas selects nothing and a key reaches no tool.
    let sel = rt.state.app().state().selection.clone();
    let (x, y) = on_window(&rt, (210.0, 30.0));
    rt.pointer_down(x, y);
    rt.pointer_up(x, y);
    settle(&mut rt);
    assert_eq!(
        rt.state.app().state().selection,
        sel,
        "a press behind the view selects nothing"
    );
    press(&mut rt, Key::Escape);
    assert!(element(&rt, "manage").is_none());
    assert_eq!(focused(&rt).as_deref(), Some("var-manage"));
}

#[test]
fn the_name_of_a_collection_is_checked_in_its_field_with_the_rules_own_words_and_a_good_one_adds_it_once()
 {
    let mut rt = opened();
    let field = "manage-new-collection";
    let before = ops(&rt).len();
    enter(&mut rt, field, "Bad Name");
    assert!(
        words(&rt, field)
            .iter()
            .any(|w| w.starts_with("Use lowercase letters")),
        "the refusal is in the field"
    );
    press(&mut rt, Key::Enter);
    assert_eq!(ops(&rt).len(), before, "nothing was sent");
    let collections = rt.state.app().vars().collections.len();
    enter(&mut rt, field, "spacing");
    press(&mut rt, Key::Enter);
    assert_eq!(ops(&rt).len(), before + 1, "one op");
    assert_eq!(rt.state.app().vars().collections.len(), collections + 1);
    let made = rt.state.app().vars().collections.last().cloned().unwrap();
    assert_eq!(made.name, "spacing");
    assert_eq!(
        text_of(&rt, "manage-title"),
        "spacing",
        "the new collection is the one shown"
    );
    assert_eq!(shown(&rt, field), "", "the form starts again");
}

fn text_of(rt: &Rt, key: &str) -> String {
    must(rt, key).text.unwrap_or_default()
}

#[test]
fn a_mode_is_added_after_the_last_copying_the_one_picked_and_a_variable_with_its_type() {
    let mut rt = opened();
    click_under(
        &mut rt,
        &keys::collection("manage-copy-from", "c1"),
        "copy-from-dark",
    );
    enter(&mut rt, "manage-new-mode", "auto");
    press(&mut rt, Key::Enter);
    let c = rt.state.app().vars().collection("c1").cloned().unwrap();
    assert_eq!(c.modes.len(), 3);
    assert_eq!(c.modes[2].name, "auto");
    let round = rt.state.app().vars().variable("round").cloned().unwrap();
    assert_eq!(
        serde_json::to_value(&round.values[&c.modes[2].id]).unwrap(),
        serde_json::to_value(&round.values["dark"]).unwrap(),
        "it copied the dark mode"
    );
    // A name that a mode has is a warning and not a refusal.
    enter(&mut rt, "manage-new-mode", "Light");
    assert!(
        element(&rt, "manage-note-mode").is_some()
            || anywhere(
                &rt,
                "A mode with this name already exists in this collection. Both are kept, so tell them apart."
            )
    );
    clear(&mut rt, "manage-new-mode");
    // A variable: the type, then the name.
    click_under(&mut rt, "manage-new-type", "new-type-number");
    enter(&mut rt, "manage-new-variable", "scale");
    press(&mut rt, Key::Enter);
    let scale = rt
        .state
        .app()
        .vars()
        .variables
        .iter()
        .find(|v| v.name == "scale")
        .cloned()
        .expect("the variable");
    assert_eq!(format!("{:?}", scale.kind), "Number");
    let row = keys::variable("manage-var", &scale.id);
    assert!(element(&rt, &row).is_some(), "the table lists it");
    assert_eq!(
        text_of(&rt, &keys::variable("manage-var-type", &scale.id)),
        "Number"
    );
}

#[test]
fn renaming_a_variable_is_one_op_the_binding_stays_the_focus_goes_back_and_one_undo_takes_it_back()
{
    let mut rt = bound();
    let button = "manage-rename@variable@bg";
    assert_eq!(must(&rt, button).label.as_deref(), Some("Rename bg"));
    click(&mut rt, button);
    assert_eq!(
        shown(&rt, "manage-renaming"),
        "bg",
        "the field is prefilled"
    );
    let before = ops(&rt).len();
    enter(&mut rt, "manage-renaming", "surface");
    assert_eq!(ops(&rt).len(), before, "typing sends nothing");
    press(&mut rt, Key::Enter);
    assert_eq!(ops(&rt).len(), before + 1, "one rename");
    assert_eq!(name_of(&rt, "bg").as_deref(), Some("surface"));
    assert_eq!(
        fill_of(&rt, "r1"),
        json!({"var": "bg"}),
        "the id and the binding stay"
    );
    assert_eq!(
        text_of(&rt, &keys::variable("manage-var-name", "bg")),
        "surface"
    );
    assert_eq!(
        focused(&rt).as_deref(),
        Some(button),
        "the focus is back on the Rename button"
    );
    // The binding still shows in the panel under the new name, and the canvas still paints the variable.
    act(
        &mut rt,
        vec![Action::Manage {
            op: meldframe_app::ManageOp::Close {},
        }],
    );
    assert!(
        words(&rt, "prop-fill-bound").iter().any(|w| w == "surface"),
        "the chip names the variable by its new name: {:?}",
        words(&rt, "prop-fill-bound")
    );
    assert_eq!(
        rt.state
            .app()
            .scene()
            .iter()
            .find(|b| b.id == "r1")
            .and_then(|b| b.fill),
        Some(0xff_ff_ff)
    );
    undo_key(&mut rt);
    assert_eq!(
        name_of(&rt, "bg").as_deref(),
        Some("bg"),
        "one undo took the rename back"
    );
}

#[test]
fn a_name_the_collection_has_is_refused_in_the_field_and_escape_cancels_only_the_edit() {
    let mut rt = opened();
    let button = "manage-rename@variable@round";
    click(&mut rt, button);
    enter(&mut rt, "manage-renaming", "bg");
    assert!(
        words(&rt, "manage-renaming")
            .contains(&"A variable in this collection already has this name.".to_owned())
    );
    let before = ops(&rt).len();
    press(&mut rt, Key::Enter);
    assert_eq!(ops(&rt).len(), before, "nothing was sent");
    press(&mut rt, Key::Escape);
    assert!(
        element(&rt, "manage-renaming").is_none(),
        "the edit is cancelled"
    );
    assert!(element(&rt, "manage").is_some(), "the view stays open");
    assert_eq!(name_of(&rt, "round").as_deref(), Some("round"));
    assert_eq!(focused(&rt).as_deref(), Some(button));
}

#[test]
fn the_question_before_a_removal_takes_the_focus_on_cancel_escape_closes_only_it_and_a_plain_removal_goes_after_it()
 {
    let mut rt = opened();
    let ask = "manage-remove@variable@round";
    click(&mut rt, ask);
    assert_eq!(
        focused(&rt).as_deref(),
        Some("remove-cancel"),
        "the safe answer has the focus"
    );
    assert!(text_of(&rt, "remove-text").contains("Nothing uses it"));
    press(&mut rt, Key::Escape);
    assert!(element(&rt, "remove-text").is_none() && element(&rt, "manage").is_some());
    assert!(name_of(&rt, "round").is_some(), "nothing was removed");
    assert_eq!(
        focused(&rt).as_deref(),
        Some(ask),
        "Escape gave the focus back to the button that asked"
    );
    click(&mut rt, ask);
    click(&mut rt, "remove-cancel");
    assert!(name_of(&rt, "round").is_some(), "Cancel changes nothing");
    click(&mut rt, ask);
    click(&mut rt, "remove-confirm-yes");
    assert!(
        name_of(&rt, "round").is_none(),
        "the confirmed removal went ahead"
    );
    undo_key(&mut rt);
    assert!(name_of(&rt, "round").is_some(), "one undo brought it back");
}

#[test]
fn a_used_variable_is_detached_as_a_literal_and_one_undo_brings_the_variable_and_the_binding_back()
{
    let mut rt = bound();
    click(&mut rt, "manage-remove@variable@bg");
    let words = text_of(&rt, "remove-text");
    assert!(words.contains("1 use"), "{words}");
    let before = ops(&rt).len();
    click(&mut rt, "remove-confirm-yes");
    assert!(name_of(&rt, "bg").is_none(), "the variable is gone");
    assert_eq!(
        fill_of(&rt, "r1"),
        json!("#ffffff"),
        "the use is the literal the mode showed"
    );
    assert_eq!(
        json_of(&ops(&rt)[before..]).len(),
        2,
        "the detach and the removal are two commands that one undo takes back together"
    );
    undo_key(&mut rt);
    assert!(name_of(&rt, "bg").is_some(), "the variable is back");
    assert_eq!(
        fill_of(&rt, "r1"),
        json!({"var": "bg"}),
        "and so is the binding"
    );
}

#[test]
fn a_variable_removed_by_another_actor_while_its_field_is_open_closes_the_field() {
    let mut rt = opened();
    click(&mut rt, "manage-rename@variable@round");
    assert!(element(&rt, "manage-renaming").is_some());
    let remove: Command =
        serde_json::from_value(json!({"type": "removeVariable", "id": "round"})).unwrap();
    act(&mut rt, vec![from_another_actor(1, remove)]);
    assert!(name_of(&rt, "round").is_none());
    assert!(
        element(&rt, "manage-renaming").is_none(),
        "the field closed"
    );
    assert!(element(&rt, "manage").is_some(), "the view stays");
}
