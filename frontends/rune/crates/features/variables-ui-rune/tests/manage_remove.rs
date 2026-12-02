//! Removing in the manage view, on the data of the real app layer: the Remove button asks first, the question takes the focus on Cancel
//! and answers with Detach or Remove, Escape cancels the question and not the view, and one undo puts a detach back.

mod common;

use common::*;
use meldframe_app::{Action, ManageOp};
use meldframe_ui_rune::bound::Theme;
use rune::Key;
use serde_json::json;

fn opened() -> Rt {
    let mut rt = window_with(nodes(FILE), variables(), &["r1"], Theme::Dark);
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

fn focus_key(rt: &Rt) -> Option<String> {
    focused(rt).and_then(|e| e.key)
}

#[test]
fn removing_an_unused_variable_asks_first_with_the_focus_on_cancel_and_cancel_gives_the_focus_back()
{
    let mut rt = opened();
    let ask = "manage-remove@variable@accent";
    click(&mut rt, ask);
    assert_eq!(
        sent_json(&rt),
        [
            json!({"type": "manage", "op": {"type": "askRemove", "target": {"kind": "variable", "id": "accent"}}})
        ]
    );
    assert_eq!(
        a11y(&rt, "manage-question@variable@accent")["name"],
        "Confirm the removal"
    );
    assert_eq!(
        text(&rt, "remove-text").as_deref(),
        Some("Remove \u{201c}accent\u{201d}? Nothing uses it. Undo brings it back.")
    );
    assert_eq!(
        focus_key(&rt).as_deref(),
        Some("remove-cancel"),
        "the safe answer has the focus"
    );
    press_key(&mut rt, Key::Enter);
    assert_eq!(
        sent_json(&rt).last().unwrap(),
        &json!({"type": "manage", "op": {"type": "cancelRemove"}})
    );
    assert!(element(&rt, "remove-text").is_none());
    assert_eq!(
        focus_key(&rt).as_deref(),
        Some(ask),
        "back on the button that asked"
    );
    assert!(
        rt.state.app.vars().variable("accent").is_some(),
        "nothing was removed"
    );
    // Remove goes ahead.
    click(&mut rt, ask);
    click(&mut rt, "remove-confirm-yes");
    assert!(rt.state.app.vars().variable("accent").is_none());
    act(&mut rt, Action::Undo {});
    assert!(
        rt.state.app.vars().variable("accent").is_some(),
        "one undo brings it back"
    );
}

#[test]
fn escape_cancels_the_question_only_and_a_question_for_another_row_takes_the_focus_again() {
    let mut rt = opened();
    click(&mut rt, "manage-remove@variable@accent");
    press_key(&mut rt, Key::Escape);
    assert!(
        element(&rt, "remove-text").is_none() && element(&rt, "manage").is_some(),
        "the dialog stays"
    );
    click(&mut rt, "manage-remove@variable@accent");
    press_key(&mut rt, Key::Tab);
    assert_eq!(focus_key(&rt).as_deref(), Some("remove-confirm-yes"));
    click(&mut rt, "manage-remove@variable@ink");
    assert!(text(&rt, "remove-text").is_some_and(|t| t.contains("ink")));
    assert_eq!(
        focus_key(&rt).as_deref(),
        Some("remove-cancel"),
        "a new question starts again"
    );
}

#[test]
fn a_used_variable_is_detached_with_its_uses_and_one_undo_puts_it_all_back() {
    let mut rt = opened();
    // `bg` is used by the alias `ink` and, once bound, by the field of the selected node.
    act(
        &mut rt,
        Action::BindProperty {
            id: "r1".into(),
            field: meldframe_app::BindField::Fill,
            variable: Some("bg".into()),
        },
    );
    click(&mut rt, "manage-remove@variable@bg");
    let words = text(&rt, "remove-text").expect("the question");
    assert!(words.starts_with("\u{201c}bg\u{201d} has 2 uses (node fields and aliases). Detach turns each use into a plain value"), "{words}");
    assert_eq!(
        text(&rt, "remove-confirm-yes")
            .or_else(|| a11y(&rt, "remove-confirm-yes")["name"]
                .as_str()
                .map(str::to_owned))
            .as_deref(),
        Some("Detach")
    );
    click(&mut rt, "remove-confirm-yes");
    assert!(rt.state.app.vars().variable("bg").is_none());
    assert!(
        rt.state.app.vars().variable("ink").unwrap().values["dark"]
            .lit()
            .is_some(),
        "the alias keeps its value"
    );
    act(&mut rt, Action::Undo {});
    assert!(rt.state.app.vars().variable("bg").is_some());
    assert!(
        rt.state.app.vars().variable("ink").unwrap().values["dark"]
            .lit()
            .is_none(),
        "and the alias is back"
    );
}

#[test]
fn a_mode_goes_with_a_plain_removal_the_first_has_no_button_and_a_collection_with_variables_is_detached()
 {
    let mut rt = opened();
    assert!(
        element(&rt, "manage-remove@mode@c1@light").is_none(),
        "the first mode is the default one and stays"
    );
    click(&mut rt, "manage-remove@mode@c1@dark");
    assert!(
        text(&rt, "remove-text")
            .is_some_and(|t| t.starts_with("Remove the mode \u{201c}Dark\u{201d}? Its values go"))
    );
    press_key(&mut rt, Key::Escape);
    click(&mut rt, "manage-remove@collection@c1");
    let words = text(&rt, "remove-text").expect("the question");
    assert!(words.starts_with("Remove the collection \u{201c}appearance\u{201d} with 5 variables? There is 1 use in the file"), "{words}");
    click(&mut rt, "remove-confirm-yes");
    assert!(rt.state.app.vars().collection("c1").is_none());
    assert_eq!(
        text(&rt, "manage-title").as_deref(),
        Some("spacing"),
        "the view shows the collection that is left"
    );
}

#[test]
fn escape_with_a_modifier_is_not_the_cancel_of_the_question() {
    let shift = rune::Mods {
        shift: true,
        ..rune::Mods::default()
    };
    let mut rt = opened();
    click(&mut rt, "manage-remove@variable@accent");
    rt.key(rune::KeyEvent {
        key: Key::Escape,
        mods: shift,
    });
    settle(&mut rt);
    assert!(
        !sent_json(&rt)
            .iter()
            .any(|a| a["op"]["type"] == "cancelRemove"),
        "Shift+Escape is not Escape"
    );
}

/// The words of a collection's removal for the number of uses the app layer counts: none, one and several.
#[test]
fn a_collection_removal_says_none_one_or_several_uses_in_the_right_number() {
    use meldframe_app::{ManageTarget, Removal};
    let words = |uses| {
        variables_ui_rune::removal_words(&Removal {
            target: ManageTarget::Collection { id: "c".into() },
            name: "x".into(),
            detach: true,
            uses,
            variables: 2,
        })
    };
    assert!(words(0).text.contains("Nothing uses them."));
    assert!(words(1).text.contains("There is 1 use in the file"));
    assert!(words(2).text.contains("There are 2 uses in the file"));
    assert_eq!(words(2).confirm, "Detach");
}
