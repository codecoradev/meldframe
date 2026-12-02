//! Renaming in the manage view, on the data of the real app layer: the Rename button opens a field with the name as it is, a rename is one
//! op and one undo and the focus goes back to the button, a refused name stays in the field with its words, and an untouched field
//! changes nothing.

mod common;

use common::*;
use meldframe_app::{Action, ManageOp};
use meldframe_ui_rune::bound::Theme;
use rune::Key;
use serde_json::json;
use variables_ui_rune::keys;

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

fn var(id: &str) -> String {
    format!("manage-rename@variable@{id}")
}

fn name_of(rt: &Rt, id: &str) -> String {
    rt.state
        .app
        .vars()
        .variable(id)
        .expect("the variable")
        .name
        .clone()
}

fn focus_key(rt: &Rt) -> Option<String> {
    focused(rt).and_then(|e| e.key)
}

#[test]
fn rename_opens_a_field_with_the_name_as_it_is_and_return_makes_one_rename_and_the_focus_goes_back()
{
    let mut rt = opened();
    click(&mut rt, &var("accent"));
    assert_eq!(
        sent_json(&rt),
        [
            json!({"type": "manage", "op": {"type": "startRename", "target": {"kind": "variable", "id": "accent"}}})
        ]
    );
    assert_eq!(shown(&rt, "manage-renaming"), "accent");
    assert_eq!(
        input(&rt, "manage-renaming").label.as_deref(),
        Some("New name of accent")
    );
    assert_eq!(
        a11y(&rt, "manage-rename-save")["name"],
        "Save the new name of accent"
    );
    assert!(
        element(&rt, &var("accent")).is_none(),
        "the button gives way to the field"
    );
    enter(&mut rt, "manage-renaming", "brand");
    assert_eq!(
        sent_json(&rt).last().unwrap(),
        &json!({"type": "manage", "op": {"type": "setRenameText", "text": "brand"}})
    );
    press_key(&mut rt, Key::Enter);
    assert_eq!(
        sent_json(&rt).last().unwrap(),
        &json!({"type": "manage", "op": {"type": "submitRename"}})
    );
    assert_eq!(name_of(&rt, "accent"), "brand");
    assert!(
        element(&rt, "manage-renaming").is_none(),
        "the field closed"
    );
    assert_eq!(
        focus_key(&rt).as_deref(),
        Some(var("accent").as_str()),
        "the focus is back on the button that opened it"
    );
    assert_eq!(
        text(&rt, &keys::variable("manage-var-name", "accent")).as_deref(),
        Some("brand")
    );
    // One undo takes it back.
    act(&mut rt, Action::Undo {});
    assert_eq!(name_of(&rt, "accent"), "accent");
}

#[test]
fn a_refused_name_stays_in_the_field_with_its_words_and_nothing_is_sent_and_escape_cancels_only_the_edit()
 {
    let mut rt = opened();
    click(&mut rt, &var("accent"));
    enter(&mut rt, "manage-renaming", "bg");
    let words = "A variable in this collection already has this name.";
    assert!(
        rt.elements()
            .iter()
            .any(|e| e.text.as_deref() == Some(words) && e.path.contains("/manage-renaming/"))
    );
    assert!(has_state(&rt, "manage-rename-save", "disabled"));
    let before = rt.state.sent.len();
    press_key(&mut rt, Key::Enter);
    assert_eq!(rt.state.sent.len(), before, "nothing was sent");
    press_key(&mut rt, Key::Escape);
    assert_eq!(
        sent_json(&rt).last().unwrap(),
        &json!({"type": "manage", "op": {"type": "cancelRename"}})
    );
    assert!(element(&rt, "manage-renaming").is_none());
    assert!(element(&rt, "manage").is_some(), "the dialog stays open");
    assert_eq!(name_of(&rt, "accent"), "accent");
    assert_eq!(focus_key(&rt).as_deref(), Some(var("accent").as_str()));
}

#[test]
fn an_untouched_field_sends_a_quiet_save_that_changes_nothing_and_says_what_a_rename_does_to_the_export()
 {
    let mut rt = opened();
    click(&mut rt, &var("accent"));
    assert!(
        text(&rt, "manage-rename-note")
            .is_some_and(|t| t.contains("The next export uses the new name."))
    );
    press_key(&mut rt, Key::Tab);
    click(&mut rt, "manage-rename-save");
    assert_eq!(
        sent_json(&rt).last().unwrap(),
        &json!({"type": "manage", "op": {"type": "submitRename"}})
    );
    assert!(
        !rt.state
            .events
            .iter()
            .any(|e| matches!(e, meldframe_app::Event::Renamed { .. })),
        "no rename was made"
    );
    assert_eq!(name_of(&rt, "accent"), "accent");
    assert!(element(&rt, "manage-renaming").is_none());
}

#[test]
fn a_name_that_changed_under_the_field_is_said() {
    let mut rt = opened();
    click(&mut rt, &var("accent"));
    let command =
        serde_json::from_value(json!({"type": "renameVariable", "id": "accent", "name": "other"}))
            .expect("a command");
    act(
        &mut rt,
        Action::EditVariables {
            commands: vec![command],
        },
    );
    assert_eq!(
        text(&rt, "manage-rename-moved").as_deref(),
        Some("This name changed to \u{201c}other\u{201d} while you were editing.")
    );
}

#[test]
fn a_mode_and_a_collection_are_renamed_in_place_and_the_first_mode_says_it_is_the_default() {
    let mut rt = opened();
    click(&mut rt, "manage-rename@mode@c1@light");
    assert!(
        text(&rt, "manage-rename-note")
            .is_some_and(|t| t.starts_with("The first mode is the default one"))
    );
    press_key(&mut rt, Key::Escape);
    click(&mut rt, "manage-rename@mode@c1@dark");
    assert!(
        text(&rt, "manage-rename-note")
            .is_some_and(|t| t.starts_with("The next export uses the new name for this mode."))
    );
    enter(&mut rt, "manage-renaming", "night");
    press_key(&mut rt, Key::Enter);
    assert_eq!(
        rt.state.app.vars().collection("c1").unwrap().modes[1].name,
        "night"
    );
    click(&mut rt, "manage-rename@collection@c1");
    assert!(
        element(&rt, "manage-title").is_none(),
        "the title gives way to the field"
    );
    assert!(
        element(&rt, "manage-rename@collection@c1").is_none(),
        "and so does the button that opened it"
    );
    enter(&mut rt, "manage-renaming", "look");
    press_key(&mut rt, Key::Enter);
    assert_eq!(text(&rt, "manage-title").as_deref(), Some("look"));
}

#[test]
fn a_text_that_is_no_change_is_never_a_refusal_in_the_note_and_one_that_is_may_be() {
    use meldframe_app::{
        ManageLimits, ManageTarget, NameCheck, NameError, RenameField, VariableEntity,
    };
    let field = |unchanged| RenameField {
        target: ManageTarget::Variable { id: "bg".into() },
        opened: "bg".into(),
        current: "bg".into(),
        text: "Bad".into(),
        check: NameCheck {
            name: "Bad".into(),
            error: Some(NameError::NotPath),
            warning: None,
        },
        unchanged,
        first: false,
    };
    let limits = ManageLimits::default();
    let note =
        |f: &RenameField| variables_ui_rune::rename_note(VariableEntity::Variable, f, &limits);
    assert_eq!(note(&field(false)).tone, variables_ui_rune::Tone::Error);
    assert_eq!(
        note(&field(true)).tone,
        variables_ui_rune::Tone::Hint,
        "the field is open on a name the file holds, whatever the rule says of it"
    );
}

fn press_with(rt: &mut Rt, key: Key, mods: rune::Mods) {
    rt.key(rune::KeyEvent { key, mods });
    settle(rt);
}

#[test]
fn return_and_escape_with_a_modifier_are_not_the_save_or_the_cancel_of_a_rename() {
    let shift = rune::Mods {
        shift: true,
        ..rune::Mods::default()
    };
    let asked = |rt: &Rt, kind: &str| sent_json(rt).iter().any(|a| a["op"]["type"] == kind);
    // Shift+Return in the field of a rename saves nothing; the plain key still does.
    let mut rt = opened();
    click(&mut rt, &var("accent"));
    enter(&mut rt, "manage-renaming", "brand");
    press_with(&mut rt, Key::Enter, shift);
    assert!(!asked(&rt, "submitRename"), "Shift+Return is not Return");
    press_with(&mut rt, Key::Escape, shift);
    assert!(!asked(&rt, "cancelRename"), "Shift+Escape is not Escape");
    press_key(&mut rt, Key::Enter);
    assert!(asked(&rt, "submitRename"));
}
