//! The Variables panel on the data of the real app layer, with no window: what the list, the counts, the mode switch, the search and the
//! value fields show and send, read from the element tree.

mod common;

use common::*;
use meldframe_ui_rune::bound::Theme;
use serde_json::json;

#[test]
fn typing_in_the_search_sends_the_text_as_it_changes_and_the_count_follows() {
    let mut rt = window(Theme::Dark);
    assert_eq!(text(&rt, "var-count").as_deref(), Some("6 of 6"));
    enter(&mut rt, "var-search", "r");
    assert_eq!(
        sent_json(&rt).last().unwrap(),
        &json!({"type": "setVariablesQuery", "query": "r"})
    );
    assert_eq!(rt.state.app.state().variables.query, "r");
    enter(&mut rt, "var-search", "round");
    assert_eq!(text(&rt, "var-count").as_deref(), Some("1 of 6"));
    assert_eq!(shown(&rt, "var-search"), "round");
    // Nothing matches: the panel says so.
    enter(&mut rt, "var-search", "zzz");
    assert_eq!(text(&rt, "var-count").as_deref(), Some("0 of 6"));
    assert_eq!(
        text(&rt, "var-empty").as_deref(),
        Some("No variable matches the search.")
    );
    // The app layer cut the text it was given (spaces around it), and the field shows its answer once the text changed under it.
    act(
        &mut rt,
        meldframe_app::Action::SetVariablesQuery {
            query: "  bg  ".into(),
        },
    );
    assert_eq!(shown(&rt, "var-search"), "bg");
}

#[test]
fn a_file_with_no_variables_says_so() {
    let rt = window_with(nodes(FILE), Vec::new(), &[], Theme::Dark);
    assert_eq!(text(&rt, "var-count").as_deref(), Some("0 of 0"));
    assert_eq!(
        text(&rt, "var-empty").as_deref(),
        Some("This file has no variables yet. An agent can import variables or add them.")
    );
}

#[test]
fn the_header_buttons_open_the_manage_view_and_the_two_dialogs_by_app_state() {
    let mut rt = window(Theme::Dark);
    click(&mut rt, "var-manage");
    assert_eq!(
        sent_json(&rt),
        [json!({"type": "manage", "op": {"type": "open"}})]
    );
    assert!(rt.state.app.state().manage.open);
    // The view is a dialog now, so a press on the page under it is a press on its scrim: close it as the host does.
    act(
        &mut rt,
        meldframe_app::Action::Manage {
            op: meldframe_app::ManageOp::Close {},
        },
    );
    click(&mut rt, "var-import");
    assert_eq!(sent_json(&rt)[2], json!({"type": "openVariablesImport"}));
    assert!(rt.state.app.state().variables_io.import_open);
    // The Import variables dialog covers the page too: close it as its Close button does.
    act(&mut rt, meldframe_app::Action::CloseVariablesImport {});
    click(&mut rt, "var-export");
    assert_eq!(sent_json(&rt)[4], json!({"type": "openVariablesExport"}));
    assert!(rt.state.app.state().variables_io.export.is_some());
    for (key, name) in [
        ("var-manage", "Manage"),
        ("var-import", "Import variables"),
        ("var-export", "Export variables"),
    ] {
        assert_eq!(a11y(&rt, key)["name"], name);
    }
}

#[test]
fn the_search_is_a_dense_field_named_for_what_it_does_with_its_words_as_the_placeholder_and_no_label_above_it()
 {
    use meldframe_ui_rune::bound::size;
    let rt = window(Theme::Dark);
    assert_eq!(
        input(&rt, "var-search").label.as_deref(),
        Some("Search variables")
    );
    assert_eq!(a11y(&rt, "input")["placeholder"], "Search variables");
    // No label is drawn above the box, so the field is as high as a dense one. (That the placeholder is drawn in the box is Rune's:
    // the element tree does not show it, and no pixel test reads it.)
    let drawn = rt
        .elements()
        .into_iter()
        .filter(|e| e.text.as_deref() == Some("Search variables"))
        .count();
    assert_eq!(drawn, 0);
    assert_eq!(must(&rt, "var-search").rect[3], size::CONTROL_MD);
}

#[test]
fn the_export_button_is_disabled_for_a_host_with_no_dialog_for_it_and_a_press_sends_nothing() {
    let mut rt = window(Theme::Dark);
    for key in ["var-manage", "var-import", "var-export"] {
        assert!(must(&rt, key).focusable, "{key} can be pressed by default");
    }
    rt.update(|s, _| s.no_export = true);
    settle(&mut rt);
    assert!(
        !must(&rt, "var-export").focusable,
        "Export variables is disabled"
    );
    for key in ["var-manage", "var-import"] {
        assert!(must(&rt, key).focusable, "{key} still can be pressed");
    }
    assert_eq!(a11y(&rt, "var-export")["name"], "Export variables");
    let before = rt.state.sent.len();
    click(&mut rt, "var-export");
    assert_eq!(rt.state.sent.len(), before, "a press sends nothing");
    assert!(rt.state.app.state().variables_io.export.is_none());
}
