//! The Import variables dialog on the data of the real app layer, with no window: it is open by app state, the text pasted into its field is
//! imported as typed and as one undo step, its result and report are drawn, a text that changes puts the result away, and Clear and Close
//! behave as the web copy's do. The limits (50 variables) and refusals are the app layer's; the dialog words them. The file the host reads
//! is in `tests/import_file.rs`.

mod common;

use common::*;
use meldframe_app::Action;
use meldframe_ui_rune::bound::Theme;
use serde_json::json;

// (The colour is written in two pieces: the literal-colour check of `ui-literals` reads a hex colour in a test as a colour of the UI.)
const CSS: &str = concat!(":root { --brand-500: #", "112233; --radius: 4px; }");

fn opened() -> Rt {
    let mut rt = window_with(nodes(FILE), Vec::new(), &[], Theme::Dark);
    widen(&mut rt);
    act(&mut rt, Action::OpenVariablesImport {});
    rt.state.sent.clear();
    rt
}

fn paste(rt: &mut Rt, css: &str) {
    tab_to_field(rt, "import-text");
    type_text(rt, css);
}

fn io(rt: &Rt) -> &meldframe_app::VariablesIo {
    &rt.state.app.state().variables_io
}

#[test]
fn the_dialog_is_open_when_the_app_layer_says_so_and_closing_it_keeps_the_text() {
    let mut rt = window_with(nodes(FILE), Vec::new(), &[], Theme::Dark);
    widen(&mut rt);
    assert!(element(&rt, "import").is_none(), "closed");
    act(&mut rt, Action::OpenVariablesImport {});
    assert_eq!(
        a11y(&rt, "import-dialog-dialog")["name"],
        "Import variables"
    );
    paste(&mut rt, CSS);
    rt.state.sent.clear();
    click(&mut rt, "import-close");
    assert_eq!(sent_json(&rt), [json!({"type": "closeVariablesImport"})]);
    assert!(element(&rt, "import").is_none(), "closed again");
    act(&mut rt, Action::OpenVariablesImport {});
    assert_eq!(
        shown(&rt, "import-text"),
        CSS,
        "a close is not a Clear: the text stays"
    );
}

#[test]
fn the_import_and_clear_buttons_wait_for_a_text() {
    let mut rt = opened();
    assert!(has_state(&rt, "import-run", "disabled"));
    assert!(has_state(&rt, "import-clear", "disabled"));
    paste(&mut rt, "   ");
    assert!(
        has_state(&rt, "import-run", "disabled"),
        "spaces are no text to import"
    );
    assert!(!has_state(&rt, "import-clear", "disabled"));
    paste(&mut rt, CSS);
    assert!(!has_state(&rt, "import-run", "disabled"));
}

#[test]
fn a_pasted_text_is_imported_as_typed_with_its_result_and_one_undo_takes_it_back() {
    let mut rt = opened();
    paste(&mut rt, CSS);
    click(&mut rt, "import-run");
    assert_eq!(
        sent_json(&rt),
        [json!({"type": "importVariables", "text": CSS})]
    );
    assert_eq!(text(&rt, "import-title").as_deref(), Some("Imported"));
    assert_eq!(rt.state.app.vars().variables.len(), 2);
    let said: Vec<String> = (0..3)
        .filter_map(|i| text(&rt, &format!("import-line@{i}")))
        .collect();
    assert!(said[0].contains("were added"), "{said:?}");
    assert_eq!(
        said.last().map(String::as_str),
        Some("One undo takes the whole import back.")
    );
    assert_eq!(
        shown(&rt, "import-text"),
        "",
        "the field starts again once it was applied"
    );
    assert!(has_state(&rt, "import-run", "disabled"));
    act(&mut rt, Action::Undo {});
    assert_eq!(
        rt.state.app.vars().variables.len(),
        0,
        "one undo takes it all back"
    );
    assert!(
        element(&rt, "import-title").is_none(),
        "and the result goes with it"
    );
    assert!(io(&rt).import_open);
}

/// A text with one custom property that is no colour and no number: it is left out, and the report says so.
const WITH_SKIP: &str = concat!(":root { --brand-500: #", "112233; --font: Inter; }");

#[test]
fn the_report_lists_what_was_left_out_with_a_key_made_of_what_it_is_about() {
    let mut rt = opened();
    paste(&mut rt, WITH_SKIP);
    click(&mut rt, "import-run");
    assert_eq!(text(&rt, "import-title").as_deref(), Some("Imported"));
    let report = a11y(&rt, "import-report");
    assert_eq!(report["name"], "Import report: 1");
    let row = rt
        .elements()
        .into_iter()
        .find(|e| {
            e.key
                .as_deref()
                .is_some_and(|k| k.starts_with("import-entry@"))
        })
        .expect("a row of the report");
    assert!(
        row.key.as_deref().unwrap().contains("--font"),
        "{:?}",
        row.key
    );
    let under = |what: &str| {
        rt.elements()
            .into_iter()
            .find(|e| e.key.as_deref() == Some(what) && e.path.starts_with(&row.path))
            .and_then(|e| e.text)
    };
    assert_eq!(under("kind").as_deref(), Some("skipped"));
    assert_eq!(under("name").as_deref(), Some("--font"));
    assert!(under("message").is_some_and(|m| !m.is_empty()));
    assert!(
        said_lines(&rt)
            .iter()
            .any(|l| l.contains("1 custom property was left out")),
        "{:?}",
        said_lines(&rt)
    );
}

fn said_lines(rt: &Rt) -> Vec<String> {
    (0..4)
        .filter_map(|i| text(rt, &format!("import-line@{i}")))
        .collect()
}

#[test]
fn a_text_of_more_than_50_variables_is_refused_with_the_pointer_to_import_tokens_and_nothing_is_added()
 {
    let mut rt = opened();
    let css: String = (0..51).map(|i| format!("--v{i}: {i}px; ")).collect();
    paste(&mut rt, &format!(":root {{ {css} }}"));
    click(&mut rt, "import-run");
    assert_eq!(
        text(&rt, "import-title").as_deref(),
        Some("Nothing was imported")
    );
    let said = said_lines(&rt).join(" ");
    assert!(said.contains("more than 50 variables"), "{said}");
    assert!(said.contains("import_tokens"), "{said}");
    assert_eq!(rt.state.app.vars().variables.len(), 0, "nothing was added");
    // Only the one action of the press was sent: no command reached the file.
    assert_eq!(rt.state.sent.len(), 1);
    assert!(
        rt.state.app.state().variables.collections.is_empty(),
        "no collection was made either"
    );
    assert!(
        !shown(&rt, "import-text").is_empty(),
        "the text stays, so it can be split"
    );
}

#[test]
fn a_second_import_of_the_same_names_is_refused_naming_the_first() {
    let mut rt = opened();
    paste(&mut rt, CSS);
    click(&mut rt, "import-run");
    paste(&mut rt, CSS);
    click(&mut rt, "import-run");
    assert_eq!(
        text(&rt, "import-title").as_deref(),
        Some("Nothing was imported")
    );
    let said = said_lines(&rt).join(" ");
    assert!(said.contains("is already in this file"), "{said}");
    assert!(
        said.contains("brand-500") || said.contains("root"),
        "{said}"
    );
    assert_eq!(
        rt.state.app.vars().variables.len(),
        2,
        "the first import stays"
    );
}

#[test]
fn a_text_with_no_variable_says_so() {
    let mut rt = opened();
    paste(&mut rt, "body { color: red; }");
    click(&mut rt, "import-run");
    assert_eq!(
        text(&rt, "import-title").as_deref(),
        Some("Nothing to import")
    );
    assert!(said_lines(&rt)[0].contains("No variable was found"));
}

#[test]
fn a_text_that_changes_puts_the_result_away_once_and_clear_starts_again() {
    let mut rt = opened();
    paste(&mut rt, "body { color: red; }");
    click(&mut rt, "import-run");
    assert!(element(&rt, "import-title").is_some());
    rt.state.sent.clear();
    paste(&mut rt, "x");
    assert_eq!(
        sent_json(&rt),
        [json!({"type": "clearVariablesImport"})],
        "one clear for the first change"
    );
    assert!(
        element(&rt, "import-title").is_none(),
        "the result was about the old text"
    );
    type_text(&mut rt, "y");
    assert_eq!(
        rt.state.sent.len(),
        1,
        "a second change has nothing more to put away"
    );
    // Clear empties the field, and sends a clear only when there is a result to put away.
    click(&mut rt, "import-clear");
    assert_eq!(shown(&rt, "import-text"), "");
    assert_eq!(rt.state.sent.len(), 1);
    paste(&mut rt, "body { color: red; }");
    click(&mut rt, "import-run");
    rt.state.sent.clear();
    click(&mut rt, "import-clear");
    assert_eq!(sent_json(&rt), [json!({"type": "clearVariablesImport"})]);
    assert!(element(&rt, "import-title").is_none());
}

#[test]
fn tab_visits_the_field_and_the_buttons_that_can_be_used_and_stays_in_the_dialog() {
    let mut rt = opened();
    assert_eq!(
        order(&mut rt),
        ["CSS to import", "Close", "Close"],
        "Clear and Import are off for no text, the close button of the kit's dialog comes last"
    );
    // The focus is in the field after the paste, so the walk starts after it and ends on it.
    paste(&mut rt, CSS);
    assert_eq!(
        order(&mut rt),
        ["Clear", "Close", "Import", "Close", "CSS to import"]
    );
}

/// The names of the controls Tab visits in the open dialog, from the first until it comes round.
fn order(rt: &mut Rt) -> Vec<String> {
    let mut seen: Vec<String> = Vec::new();
    for _ in 0..20 {
        press_key(rt, rune::Key::Tab);
        let name = focused(rt).and_then(|e| e.label).unwrap_or_default();
        if seen.first() == Some(&name) {
            break;
        }
        seen.push(name);
    }
    seen
}

#[test]
fn what_a_file_says_in_a_name_or_a_report_never_holds_a_hidden_character() {
    let mut rt = opened();
    // A custom property whose name holds a right-to-left override and a zero width space, left out as no colour and no number.
    paste(
        &mut rt,
        concat!(
            ":root { --brand-500: #",
            "112233; --fo\u{202e}nt\u{200b}: Inter; }"
        ),
    );
    click(&mut rt, "import-run");
    assert_eq!(text(&rt, "import-title").as_deref(), Some("Imported"));
    for e in rt.elements() {
        for s in [&e.text, &e.label, &e.description].into_iter().flatten() {
            assert_eq!(
                meldframe_text::first_hidden(s, true),
                None,
                "{s:?} in {}",
                e.path
            );
        }
    }
    assert_eq!(a11y(&rt, "import-report")["name"], "Import report: 1");
}

#[test]
fn the_field_starts_again_after_each_applied_import() {
    let mut rt = opened();
    paste(&mut rt, CSS);
    click(&mut rt, "import-run");
    assert_eq!(shown(&rt, "import-text"), "");
    // An undo takes the import and its result away; the next import starts the field again as well.
    act(&mut rt, Action::Undo {});
    paste(&mut rt, CSS);
    assert_eq!(shown(&rt, "import-text"), CSS);
    click(&mut rt, "import-run");
    assert_eq!(text(&rt, "import-title").as_deref(), Some("Imported"));
    assert_eq!(
        shown(&rt, "import-text"),
        "",
        "cleared for the second import too"
    );
}
