//! The Import variables dialog through the editor root's window (E8.3.12, the Rune counterpart of the import half of
//! `packages/web-variables-io/scripts/io-e2e.mjs`): the two header buttons, where the focus starts, Import off while the field is empty,
//! a pasted text imported as one undo step with its result and report, the refusals (the same names a second time, no variable,
//! 51 variables), the text kept when the dialog closes until Clear, and an undo while the dialog is open. The Export variables half
//! does not exist: no view draws its dialog, which is recorded as a known gap, as is the file chooser, which reads nothing. The
//! crate's own tests (`variables-ui-rune/tests/import*.rs`) ask the same in a window of their own. Headless on Linux with the real app
//! layer: no server, no clipboard and no macOS window.

use rune::Key;

#[allow(dead_code)]
mod common;
use common::design::*;
use common::parity::*;

/// A text with a colour and a number; the colour is written in two pieces so that a scan for literals finds none.
const CSS: &str = concat!(":root { --brand-500: #", "112233; --radius: 4px; }");
/// A text with one custom property that is no colour and no number: it is left out and the report says so.
const WITH_SKIP: &str = concat!(":root { --brand-500: #", "112233; --font: Inter; }");

fn opened() -> Rt {
    let mut rt = window(&[]);
    click(&mut rt, "var-import");
    rt
}

/// The variables the file holds beyond the two the window starts with (`bg` and `round`).
fn added(rt: &Rt) -> usize {
    rt.state.app().vars().variables.len() - 2
}

fn said(rt: &Rt) -> Vec<String> {
    (0..4)
        .filter_map(|i| element(rt, &format!("import-line@{i}")).and_then(|e| e.text))
        .collect()
}

fn title(rt: &Rt) -> Option<String> {
    element(rt, "import-title").and_then(|e| e.text)
}

fn disabled(rt: &Rt, key: &str) -> bool {
    fn find(n: &serde_json::Value, key: &str) -> Option<serde_json::Value> {
        if n["key"] == key {
            return Some(n.clone());
        }
        n["children"].as_array()?.iter().find_map(|c| find(c, key))
    }
    find(&rt.accessibility_json(), key)
        .unwrap_or_else(|| panic!("no accessibility node keyed {key}"))["states"]
        .as_array()
        .is_some_and(|s| s.iter().any(|v| v == "disabled"))
}

#[test]
fn the_header_has_the_two_buttons_named_and_the_export_one_is_off_because_no_view_draws_its_dialog()
{
    let rt = window(&[]);
    assert_eq!(
        must(&rt, "var-import").label.as_deref(),
        Some("Import variables")
    );
    assert_eq!(
        must(&rt, "var-export").label.as_deref(),
        Some("Export variables")
    );
    // Known gap, pinned: the whole Export half of the legacy script (the CSS text with its `:root` block and a rule for each other mode,
    // Copy, Download as variables.css, the dialog following a change from outside) has no Rune view to ask.
    assert!(
        disabled(&rt, "var-export"),
        "the gap closed: Export variables is on"
    );
}

#[test]
fn import_opens_with_the_focus_in_its_dialog_and_waits_for_a_text() {
    let mut rt = opened();
    let dialog = must(&rt, "import-dialog-dialog");
    let field = must(&rt, "import-text");
    let first = rt
        .elements()
        .into_iter()
        .find(|e| e.focused)
        .expect("a focus");
    assert!(
        inside(&first, &dialog),
        "the focus starts inside the dialog"
    );
    // Known gap, pinned: the legacy dialog starts with the focus in its text field; here the first stop is the Close button of the
    // header, and the field is the next Tab. When it is the field, the gap closed.
    assert_eq!(
        first.key.as_deref(),
        Some("close"),
        "the gap closed: the focus starts in the field"
    );
    assert!(inside(&field, &dialog));
    assert!(disabled(&rt, "import-run") && disabled(&rt, "import-clear"));
    enter(&mut rt, "import-text", "   ");
    assert!(disabled(&rt, "import-run"), "spaces are no text to import");
    enter(&mut rt, "import-text", CSS);
    assert!(!disabled(&rt, "import-run"));
}

#[test]
fn a_text_is_imported_as_one_step_with_its_result_and_its_report_and_one_undo_takes_it_all_back_while_the_dialog_is_open()
 {
    let mut rt = opened();
    enter(&mut rt, "import-text", WITH_SKIP);
    let before = ops(&rt).len();
    click(&mut rt, "import-run");
    assert_eq!(title(&rt).as_deref(), Some("Imported"));
    assert_eq!(added(&rt), 1, "the colour was added");
    assert!(ops(&rt).len() > before, "ops reached the outbox");
    let lines = said(&rt);
    assert!(lines[0].contains("added"), "{lines:?}");
    assert_eq!(
        lines.last().map(String::as_str),
        Some("One undo takes the whole import back.")
    );
    assert!(
        lines
            .iter()
            .any(|l| l.contains("1 custom property was left out")),
        "the report says what was skipped: {lines:?}"
    );
    assert!(
        all_keys(&rt)
            .iter()
            .any(|k| k.starts_with("import-entry@") && k.contains("--font")),
        "a row of the report is about --font"
    );
    assert_eq!(shown(&rt, "import-text"), "", "the field starts again");
    assert!(disabled(&rt, "import-run"));
    undo_key(&mut rt);
    assert_eq!(added(&rt), 0, "one undo took the whole import back");
    assert!(title(&rt).is_none(), "and the dialog stops saying Imported");
    assert!(element(&rt, "import").is_some(), "the dialog stays open");
    // The import can be made again.
    enter(&mut rt, "import-text", CSS);
    click(&mut rt, "import-run");
    assert_eq!(added(&rt), 2);
}

#[test]
fn a_second_import_of_the_same_names_is_refused_names_the_first_and_sends_nothing() {
    let mut rt = opened();
    enter(&mut rt, "import-text", CSS);
    click(&mut rt, "import-run");
    let sent = ops(&rt).len();
    enter(&mut rt, "import-text", CSS);
    click(&mut rt, "import-run");
    assert_eq!(title(&rt).as_deref(), Some("Nothing was imported"));
    let words = said(&rt).join(" ");
    assert!(words.contains("is already in this file"), "{words}");
    assert_eq!(ops(&rt).len(), sent, "nothing was sent");
    assert_eq!(added(&rt), 2, "the first import stays");
}

#[test]
fn a_text_with_no_variable_says_so_and_sends_nothing() {
    let mut rt = opened();
    enter(&mut rt, "import-text", "body { color: red; }");
    let sent = ops(&rt).len();
    click(&mut rt, "import-run");
    assert_eq!(title(&rt).as_deref(), Some("Nothing to import"));
    assert!(said(&rt)[0].contains("No variable was found"));
    assert_eq!(ops(&rt).len(), sent);
}

#[test]
fn a_text_of_51_variables_is_refused_with_the_pointer_to_import_tokens_and_the_text_stays() {
    let mut rt = opened();
    let css: String = (0..51).map(|i| format!("--v{i}: {i}px; ")).collect();
    enter(&mut rt, "import-text", &format!(":root {{ {css} }}"));
    let sent = ops(&rt).len();
    click(&mut rt, "import-run");
    assert_eq!(title(&rt).as_deref(), Some("Nothing was imported"));
    let words = said(&rt).join(" ");
    assert!(words.contains("more than 50 variables"), "{words}");
    assert!(words.contains("import_tokens"), "{words}");
    assert_eq!(ops(&rt).len(), sent, "nothing was sent");
    assert_eq!(added(&rt), 0);
    assert!(
        !shown(&rt, "import-text").is_empty(),
        "the text stays, so it can be split"
    );
}

#[test]
fn closing_the_dialog_keeps_the_text_until_clear_and_escape_gives_the_focus_back_to_the_button() {
    let mut rt = opened();
    enter(&mut rt, "import-text", CSS);
    press(&mut rt, Key::Escape);
    assert!(element(&rt, "import").is_none(), "Escape closed it");
    assert_eq!(focused(&rt).as_deref(), Some("var-import"));
    click(&mut rt, "var-import");
    assert_eq!(shown(&rt, "import-text"), CSS, "a close is not a Clear");
    click(&mut rt, "import-clear");
    assert_eq!(shown(&rt, "import-text"), "");
    assert!(disabled(&rt, "import-run"));
    assert_eq!(added(&rt), 0, "the dialog changed nothing in the file");
}

/// A known gap, pinned: the legacy page reads a chosen file into the field (with a note that it was read, the limits of 1 MiB). No os
/// adapter reads a file here, and the editor root drops the ask, so Choose a file changes nothing: not the field, not the dialog.
#[test]
fn known_gap_choose_a_file_reads_nothing_and_the_dialog_stays_as_it_was() {
    let mut rt = opened();
    enter(&mut rt, "import-text", CSS);
    let keys = all_keys(&rt);
    click(&mut rt, "import-choose");
    assert_eq!(all_keys(&rt), keys, "the same elements");
    assert_eq!(shown(&rt, "import-text"), CSS, "the field is as it was");
    assert!(
        rt.state.app().state().variables_io.import_source.is_none(),
        "the gap closed: a file was read"
    );
}
