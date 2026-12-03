//! The Variables section, the manage view and the Import variables dialog in the editor root (E8.3.3, E8.3.5), through Rune's headless
//! runtime and the real app layer: the section is in the right card above the Properties panel and folds, the search and a value field
//! send what is typed, the manage view and the import dialog open from their buttons and close with Escape (or its Close) with the focus
//! going back, they stay when the card goes, a change another actor makes shows in a field, and Choose a file does nothing yet. The
//! crate's own rules are `variables-ui-rune`'s tests. Headless on Linux: no macOS window, no GPU and no screen reader.

use meldframe_app::{Action, ActivityOp, Panel, RightTab};
use meldframe_protocol::Command;
use rune::Key;
use serde_json::{Value, json};
use variables_ui_rune::keys;

#[allow(dead_code)]
mod common;
use common::design::*;

/// What the app layer makes of a typed value or an import: the actions are the ones the panel's own tests read the wire of.
fn action(v: Value) -> Action {
    serde_json::from_value(v).expect("an action")
}

fn json_of(commands: &[Command]) -> Vec<Value> {
    commands
        .iter()
        .map(|c| serde_json::to_value(c).expect("a command is data"))
        .collect()
}

/// A text with a colour and a number, as the app layer reads it (the colour is written in two pieces, as the crate's tests do).
const CSS: &str = concat!(":root { --brand-500: #", "112233; --radius: 4px; }");

#[test]
fn the_section_is_in_the_right_card_above_the_properties_panel_with_or_without_a_selection() {
    for select in [&[][..], &["r1"][..]] {
        let rt = window(select);
        let card = must(&rt, "right-card");
        let section = must(&rt, "variables-section");
        assert!(
            inside(&section, &card),
            "{select:?}: the section is in the card"
        );
        for key in ["var-search", "var-manage", "var-import", "var-export"] {
            assert!(inside(&must(&rt, key), &card), "{select:?}: {key}");
        }
        assert!(
            section.rect[1] < must(&rt, "properties").rect[1],
            "{select:?}: the Variables section comes first, as the web copy's"
        );
        // The rows are the variables the app layer lists, by the keys the crate gives them.
        for variable in ["bg", "round"] {
            assert!(
                element(&rt, &keys::value(variable, "light")).is_some(),
                "{select:?}: the field of {variable}"
            );
        }
    }
}

#[test]
fn the_toggle_folds_the_section_and_opens_it_again_through_the_app_layer() {
    let mut rt = window(&["r1"]);
    assert!(rt.state.app().state().panels.variables);
    assert_eq!(
        pressed(&rt, "toggle-variables"),
        Some(true),
        "on while open"
    );
    click(&mut rt, "toggle-variables");
    assert!(!rt.state.app().state().panels.variables);
    assert_eq!(pressed(&rt, "toggle-variables"), Some(false), "off folded");
    assert!(element(&rt, "variables").is_none(), "the panel is folded");
    assert!(
        element(&rt, "toggle-variables").is_some() && element(&rt, "properties").is_some(),
        "the toggle and the Properties panel stay"
    );
    click(&mut rt, "toggle-variables");
    assert!(rt.state.app().state().panels.variables);
    assert_eq!(pressed(&rt, "toggle-variables"), Some(true));
    assert!(element(&rt, "variables").is_some());
    // The same action from elsewhere (the app layer's key table makes it) is followed too.
    act(
        &mut rt,
        vec![Action::TogglePanel {
            panel: Panel::Variables,
        }],
    );
    assert!(element(&rt, "variables").is_none());
}

#[test]
fn the_search_is_sent_as_it_is_typed_and_the_count_is_the_app_layers() {
    let mut rt = window(&[]);
    assert_eq!(
        must(&rt, "var-count").text.as_deref(),
        Some("2 of 2"),
        "two variables of two"
    );
    enter(&mut rt, "var-search", "bg");
    let p = &rt.state.app().state().variables;
    assert_eq!(p.query, "bg");
    assert_eq!(
        must(&rt, "var-count").text,
        Some(format!("{} of {}", p.matched, p.total))
    );
    assert_eq!(p.matched, 1);
    assert!(element(&rt, &keys::value("round", "light")).is_none());
}

#[test]
fn a_value_typed_and_committed_is_one_op_that_the_app_layer_makes_of_the_same_text() {
    let mut rt = window(&[]);
    let field = keys::value("round", "light");
    assert_eq!(shown(&rt, &field), "4");
    let before = ops(&rt).len();
    enter(&mut rt, &field, "7");
    assert_eq!(ops(&rt).len(), before, "typing sends nothing");
    press(&mut rt, Key::Enter);
    let typed = json!({"type": "typed", "entry": {"type": "variableValue", "variable": "round", "mode": "light", "text": "7"}});
    let mut reference = state(Vec::new());
    let start = ops_of(&reference).len();
    reference.act(action(typed));
    let want = json_of(&ops_of(&reference)[start..]);
    assert_eq!(want.len(), 1);
    assert_eq!(json_of(&ops(&rt)[before..]), want);
    assert_eq!(shown(&rt, &field), "7");
}

#[test]
fn a_value_another_actor_changed_shows_in_its_field_even_with_a_text_typed_in_it() {
    let mut rt = window(&[]);
    let field = keys::value("round", "light");
    enter(&mut rt, &field, "9");
    act(
        &mut rt,
        vec![from_another_actor(
            1,
            serde_json::from_value(
                json!({"type": "setVariableValue", "id": "round", "mode": "light", "value": 6}),
            )
            .expect("a command"),
        )],
    );
    assert_eq!(shown(&rt, &field), "6");
}

#[test]
fn the_manage_view_opens_from_its_button_and_closes_with_escape_and_the_focus_goes_back() {
    let mut rt = window(&["r1"]);
    assert!(element(&rt, "manage").is_none());
    click(&mut rt, "var-manage");
    assert!(rt.state.app().state().manage.open);
    assert!(element(&rt, "manage").is_some(), "the dialog is drawn");
    assert!(
        element(&rt, &keys::collection("manage-collection", "c1")).is_some(),
        "with the collection of the file, by the crate's key"
    );
    press(&mut rt, Key::Escape);
    assert!(!rt.state.app().state().manage.open);
    assert!(element(&rt, "manage").is_none(), "Escape closed it");
    assert_eq!(
        focused(&rt).as_deref(),
        Some("var-manage"),
        "the focus is on the button that opened it"
    );
}

#[test]
fn the_import_dialog_opens_from_its_button_imports_the_text_as_one_batch_and_closes_with_its_button()
 {
    let mut rt = window(&[]);
    click(&mut rt, "var-import");
    assert!(element(&rt, "import").is_some());
    enter(&mut rt, "import-text", CSS);
    let before = ops(&rt).len();
    click(&mut rt, "import-run");
    let mut reference = state(Vec::new());
    let start = ops_of(&reference).len();
    reference.act(action(json!({"type": "importVariables", "text": CSS})));
    let want = json_of(&ops_of(&reference)[start..]);
    assert!(!want.is_empty(), "the reference imports two variables");
    assert_eq!(json_of(&ops(&rt)[before..]), want);
    let total = |s: &meldframe_desktop::State| s.app().state().variables.total;
    assert_eq!(total(&rt.state), total(&reference));
    click(&mut rt, "import-close");
    assert!(element(&rt, "import").is_none());
    assert_eq!(
        focused(&rt).as_deref(),
        Some("var-import"),
        "the focus is on the button that opened it"
    );
}

#[test]
fn choose_a_file_does_nothing_yet_the_dialog_stays_as_it_was_and_nothing_is_sent() {
    let mut rt = window(&[]);
    click(&mut rt, "var-import");
    let before = (
        ops(&rt).len(),
        rt.state.app().state().variables_io.import_open,
        all_keys(&rt),
    );
    click(&mut rt, "import-choose");
    assert_eq!(
        (
            ops(&rt).len(),
            rt.state.app().state().variables_io.import_open,
            all_keys(&rt)
        ),
        before,
        "no op, the dialog open, the same elements"
    );
    assert!(rt.state.app().state().variables_io.import_source.is_none());
}

#[test]
fn the_dialogs_stay_when_the_card_folds_or_the_tab_changes() {
    let mut rt = window(&["r1"]);
    act(
        &mut rt,
        vec![
            Action::Manage {
                op: meldframe_app::ManageOp::Open {},
            },
            Action::OpenVariablesImport {},
        ],
    );
    assert!(element(&rt, "manage").is_some() && element(&rt, "import").is_some());
    act(
        &mut rt,
        vec![Action::TogglePanel {
            panel: Panel::Properties,
        }],
    );
    assert!(element(&rt, "right-card").is_none(), "the card is folded");
    assert!(
        element(&rt, "manage").is_some() && element(&rt, "import").is_some(),
        "the dialogs are the app layer's state, not the card's"
    );
    act(
        &mut rt,
        vec![
            Action::TogglePanel {
                panel: Panel::Properties,
            },
            Action::Activity {
                op: ActivityOp::SetTab {
                    tab: RightTab::Activity,
                },
            },
        ],
    );
    assert!(element(&rt, "variables").is_none(), "the Activity tab");
    assert!(element(&rt, "manage").is_some() && element(&rt, "import").is_some());
}

#[test]
fn the_export_variables_button_is_disabled_because_no_view_draws_its_dialog() {
    let mut rt = window(&["row"]);
    assert!(rt.state.app().state().variables_io.export.is_none());
    // Known gap (E8.3.5): no crate draws the dialog. An open one that nothing draws would hold the plain keys (`App::dialog_open`),
    // stop the palette and have nothing on screen to close it, so the button is drawn disabled: it keeps its name and role, and
    // the keyboard does not reach it.
    let button = must(&rt, "var-export");
    assert!(!button.focusable, "disabled");
    assert_eq!(button.label.as_deref(), Some("Export variables"));
    let before = rt.state.outbox().len();
    click(&mut rt, "var-export");
    assert!(
        rt.state.app().state().variables_io.export.is_none(),
        "the app layer was not asked"
    );
    assert_eq!(rt.state.outbox().len(), before);
    assert!(element(&rt, "export").is_none());
    // The editor still answers: Delete takes the selected frame out of the file.
    press(&mut rt, Key::Delete);
    assert!(rt.state.app().nodes().iter().all(|n| n.id != "row"));
}

/// Tab until a button inside the dialog keyed `dialog` has the focus (the dialog traps it), and say which.
fn tab_to_a_button(rt: &mut Rt, dialog: &str) -> String {
    let root = must(rt, dialog).path;
    for _ in 0..16 {
        press(rt, Key::Tab);
        if let Some(e) = rt.elements().into_iter().find(|e| e.focused)
            && e.role == "button"
            && e.path.starts_with(&format!("{root}/"))
        {
            return e.key.expect("a button has a key");
        }
    }
    panic!("Tab did not reach a button inside {dialog}");
}

#[test]
fn delete_and_an_arrow_pressed_on_a_button_inside_a_dialog_do_nothing_to_the_selection_behind_it() {
    for (open, dialog) in [
        (
            Action::Manage {
                op: meldframe_app::ManageOp::Open {},
            },
            "manage",
        ),
        (Action::OpenVariablesImport {}, "import"),
    ] {
        let mut rt = window(&["r1"]);
        act(&mut rt, vec![open]);
        let button = tab_to_a_button(&mut rt, dialog);
        let before = ops(&rt).len();
        for key in [Key::Delete, Key::Backspace, Key::Right, Key::Down] {
            press(&mut rt, key);
        }
        let node = rt
            .state
            .app()
            .nodes()
            .iter()
            .find(|n| n.id == "r1")
            .cloned();
        let node = node.unwrap_or_else(|| panic!("{dialog}: Delete on {button} deleted the node"));
        assert_eq!(
            (node.x, node.y),
            (10.5, 20.0),
            "{dialog}: an arrow on {button} moved it"
        );
        assert_eq!(ops(&rt).len(), before, "{dialog}: nothing was sent");
        assert_eq!(rt.state.app().state().selection, ["r1"]);
    }
}
