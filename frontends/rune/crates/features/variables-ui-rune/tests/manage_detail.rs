//! The collection the manage view shows, on the data of the real app layer: its name and summary, its modes and variables, the forms that
//! add a mode and a variable with what the app layer says of a name, and the empty and the cut list. The collections and the form that
//! adds one are in `tests/manage.rs`.

mod common;

use common::*;
use meldframe_app::{Action, ManageOp};
use meldframe_ui_rune::bound::Theme;
use rune::Key;
use serde_json::json;
use variables_ui_rune::keys;

fn opened() -> Rt {
    let mut rt = window(Theme::Dark);
    widen(&mut rt);
    act(
        &mut rt,
        Action::Manage {
            op: ManageOp::Open {},
        },
    );
    rt.state.sent.clear();
    rt
}

fn sent(rt: &Rt) -> Vec<serde_json::Value> {
    sent_json(rt)
}

#[test]
fn the_collection_shown_has_its_title_summary_modes_and_variables() {
    let mut rt = window(Theme::Dark);
    widen(&mut rt);
    act(
        &mut rt,
        Action::Manage {
            op: ManageOp::Open {},
        },
    );
    assert_eq!(text(&rt, "manage-title").as_deref(), Some("appearance"));
    // The use of `bg` by the alias `ink` is the one use of the collection.
    assert_eq!(
        text(&rt, "manage-summary").as_deref(),
        Some("5 variables \u{b7} 1 use \u{b7} 2 modes")
    );
    assert_eq!(
        text(&rt, &keys::mode("manage-mode", "c1", "light")).as_deref(),
        None
    );
    let default = must(&rt, &keys::mode("manage-mode", "c1", "light"));
    assert!(
        rt.elements()
            .iter()
            .any(|e| e.text.as_deref() == Some("default") && e.path.starts_with(&default.path))
    );
    for id in ["bg", "round"] {
        assert!(element(&rt, &keys::variable("manage-var", id)).is_some());
    }
    assert_eq!(
        text(&rt, &keys::variable("manage-var-type", "round")).as_deref(),
        Some("Number")
    );
    assert_eq!(
        text(&rt, &keys::variable("manage-var-uses", "bg")).as_deref(),
        Some("1")
    );
}

#[test]
fn the_detail_follows_the_collection_the_app_layer_says_is_chosen() {
    let mut rt = opened();
    click(&mut rt, &keys::collection("manage-collection", "c2"));
    assert_eq!(text(&rt, "manage-title").as_deref(), Some("spacing"));
    assert!(element(&rt, &keys::variable("manage-var", "gap")).is_some());
    assert!(element(&rt, &keys::variable("manage-var", "bg")).is_none());
}

#[test]
fn the_summary_says_at_least_when_a_search_leaves_some_uses_out() {
    let mut rt = window(Theme::Dark);
    widen(&mut rt);
    act(
        &mut rt,
        Action::Manage {
            op: ManageOp::Open {},
        },
    );
    act(&mut rt, Action::SetVariablesQuery { query: "ro".into() });
    assert_eq!(
        text(&rt, "manage-summary").as_deref(),
        Some("1 variable \u{b7} at least 0 uses \u{b7} 2 modes")
    );
}

#[test]
fn the_other_two_forms_say_what_the_app_layer_says_of_a_name() {
    let mut rt = opened();
    // A variable that the collection has already is refused; a hidden character is refused; a mode of a name it has is a warning only.
    enter(&mut rt, "manage-new-variable", "bg");
    let all = |rt: &Rt, words: &str| {
        rt.elements()
            .iter()
            .any(|e| e.text.as_deref() == Some(words))
    };
    assert!(all(
        &rt,
        "A variable in this collection already has this name."
    ));
    assert!(has_state(&rt, "manage-add-variable", "disabled"));
    enter(&mut rt, "manage-new-mode", "a\u{200b}b");
    assert!(all(
        &rt,
        "A name cannot hold control, direction or invisible characters."
    ));
    enter(&mut rt, "manage-new-mode", &"m".repeat(65));
    assert!(all(&rt, "Use 64 characters or fewer."));
    enter(&mut rt, "manage-new-mode", "light");
    assert_eq!(
        text(&rt, "manage-note-mode").as_deref(),
        Some(
            "A mode with this name already exists in this collection. Both are kept, so tell them apart."
        )
    );
    assert!(
        !has_state(&rt, "manage-add-mode", "disabled"),
        "a warning does not stop the person"
    );
    clear(&mut rt, "manage-new-mode");
    assert!(
        element(&rt, "manage-note-mode").is_none(),
        "a mode has no rule to say"
    );
}

#[test]
fn a_mode_is_added_after_the_last_with_the_values_of_the_mode_picked_and_a_variable_with_its_type()
{
    let mut rt = opened();
    click_under(
        &mut rt,
        &keys::collection("manage-copy-from", "c1"),
        "copy-from-dark",
    );
    enter(&mut rt, "manage-new-mode", "auto");
    press_key(&mut rt, Key::Enter);
    assert_eq!(
        sent(&rt).last().unwrap(),
        &json!({"type": "addMode", "collection": "c1", "name": "auto", "copyFrom": "dark"})
    );
    let c = &rt.state.app.state().variables.collections[0];
    assert_eq!(c.modes.len(), 3);
    assert_eq!(c.modes[2].name, "auto");
    let round = c.variables.iter().find(|v| v.id == "round").unwrap();
    assert_eq!(
        round.values[2].text, round.values[1].text,
        "it copied the dark mode"
    );
    // A variable: choose the type, then add.
    click_under(&mut rt, "manage-new-type", "new-type-number");
    enter(&mut rt, "manage-new-variable", "scale");
    press_key(&mut rt, Key::Enter);
    let last = sent(&rt).last().unwrap().clone();
    assert_eq!(
        last,
        json!({"type": "addVariable", "collection": "c1", "name": "scale", "kind": "number"})
    );
    assert!(
        rt.state.app.state().variables.collections[0]
            .variables
            .iter()
            .any(|v| v.name == "scale")
    );
}

#[test]
fn an_empty_collection_and_a_list_cut_at_the_cap_say_so() {
    // A collection with no variable.
    let mut rt = window_with(
        nodes(FILE),
        variables().into_iter().take(1).collect(),
        &[],
        Theme::Dark,
    );
    widen(&mut rt);
    act(
        &mut rt,
        Action::Manage {
            op: ManageOp::Open {},
        },
    );
    assert_eq!(
        text(&rt, "manage-no-variables").as_deref(),
        Some("This collection has no variables yet. Add one above.")
    );
    assert!(element(&rt, "manage-vars").is_none());
    // 203 variables: 200 are listed, and the view says the counts are partial.
    let mut rt = common::states::cut(203, Theme::Dark);
    widen(&mut rt);
    act(
        &mut rt,
        Action::Manage {
            op: ManageOp::Open {},
        },
    );
    assert_eq!(
        text(&rt, "manage-cut").as_deref(),
        Some("Showing 200 of 203 variables.")
    );
    assert_eq!(
        text(&rt, "text").as_deref(),
        Some("This file has more variables than the list holds, so some counts are partial.")
    );
    assert!(
        element(&rt, "manage-clear-search").is_none(),
        "no search to clear"
    );
    assert_eq!(
        text(&rt, "manage-summary").as_deref(),
        Some("203 variables \u{b7} at least 0 uses \u{b7} 1 mode")
    );
}

#[test]
fn a_mode_copies_the_default_one_until_another_is_picked() {
    let mut rt = opened();
    enter(&mut rt, "manage-new-mode", "auto");
    press_key(&mut rt, Key::Enter);
    assert_eq!(
        sent(&rt).last().unwrap(),
        &json!({"type": "addMode", "collection": "c1", "name": "auto", "copyFrom": "light"})
    );
}

#[test]
fn the_mode_a_new_one_copies_goes_back_to_the_default_when_the_one_picked_is_removed() {
    let mut rt = opened();
    let copy = keys::collection("manage-copy-from", "c1");
    click_under(&mut rt, &copy, "copy-from-dark");
    assert!(has_state(&rt, "copy-from-dark", "checked"));
    act(
        &mut rt,
        Action::RemoveMode {
            collection: "c1".into(),
            mode: "dark".into(),
        },
    );
    assert!(element(&rt, "copy-from-dark").is_none(), "the mode is gone");
    assert!(
        has_state(&rt, "copy-from-light", "checked"),
        "the default one is chosen again"
    );
}
