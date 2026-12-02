//! The file the host reads into the Import variables dialog, on the data of the real app layer: Choose a file asks the host, the text of the
//! file it read fills the field with a note, a file that was not read leaves the field as it was and says why, the name of a file is
//! cleaned by the app layer, and typing or an applied import starts the note again.

mod common;

use common::import::*;
use common::*;
use meldframe_app::Action;
use serde_json::json;
use variables_ui_rune::FileRead;

/// What a host does with a file the person chose: it reads it, hands the result to the panel, and gives the app layer the actions that
/// come back.
fn chosen(rt: &mut Rt, read: FileRead) -> Vec<Action> {
    let mut actions = Vec::new();
    rt.update(|s, _| {
        let ticket = s.ui.begin_choose();
        actions = s.ui.file_read(ticket, read);
        for a in actions.clone() {
            s.dispatch(a);
        }
    });
    settle(rt);
    actions
}

fn json_of(actions: &[Action]) -> Vec<serde_json::Value> {
    actions
        .iter()
        .map(|a| serde_json::to_value(a).expect("an action is data"))
        .collect()
}

/// The words in the note under the field, if there are any.
fn note(rt: &Rt) -> Option<String> {
    let root = must(rt, "import-note").path;
    rt.elements()
        .into_iter()
        .find(|e| e.path.starts_with(&format!("{root}/")) && e.text.is_some())
        .and_then(|e| e.text)
}

#[test]
fn choose_a_file_asks_the_host_and_the_file_it_read_fills_the_field_with_a_note() {
    let mut rt = opened();
    click(&mut rt, "import-choose");
    assert_eq!(
        rt.state.chose_file, 1,
        "the host is asked for its file chooser"
    );
    assert!(
        rt.state.sent.is_empty(),
        "and the app layer is told nothing yet"
    );
    let actions = chosen(
        &mut rt,
        FileRead::Text {
            name: "colors.css".into(),
            bytes: 2048,
            text: CSS.into(),
        },
    );
    assert_eq!(
        json_of(&actions),
        [json!({"type": "chooseVariablesImportSource", "name": "colors.css"})]
    );
    assert_eq!(shown(&rt, "import-text"), CSS);
    assert_eq!(
        note(&rt).as_deref(),
        Some("Read colors.css (2.0 KiB). Check it, then import.")
    );
    // Typing puts the name of the file away, and the note with it.
    rt.state.sent.clear();
    paste(&mut rt, "x");
    assert_eq!(sent_json(&rt), [json!({"type": "clearVariablesImport"})]);
    assert_eq!(note(&rt), None);
    assert!(io(&rt).import_source.is_none());
}

#[test]
fn a_file_that_is_applied_starts_the_field_and_the_note_again() {
    let mut rt = opened();
    chosen(
        &mut rt,
        FileRead::Text {
            name: "colors.css".into(),
            bytes: 40,
            text: CSS.into(),
        },
    );
    click(&mut rt, "import-run");
    assert_eq!(text(&rt, "import-title").as_deref(), Some("Imported"));
    assert_eq!(shown(&rt, "import-text"), "");
    assert_eq!(note(&rt), None, "the note would still say a file was read");
}

#[test]
fn a_file_chosen_after_a_result_puts_the_result_away_first() {
    let mut rt = opened();
    paste(&mut rt, "body { color: red; }");
    click(&mut rt, "import-run");
    assert!(element(&rt, "import-title").is_some());
    let actions = chosen(
        &mut rt,
        FileRead::Text {
            name: "a.css".into(),
            bytes: 10,
            text: CSS.into(),
        },
    );
    assert_eq!(
        json_of(&actions),
        [
            json!({"type": "clearVariablesImport"}),
            json!({"type": "chooseVariablesImportSource", "name": "a.css"})
        ]
    );
    assert!(element(&rt, "import-title").is_none());
}

#[test]
fn a_file_that_is_not_read_leaves_the_field_as_it_was_and_says_why() {
    let mut rt = opened();
    paste(&mut rt, CSS);
    for (read, words) in [
        (
            FileRead::TooLarge {
                bytes: 2 * 1024 * 1024,
            },
            "This file is 2.0 MiB. A style sheet of more than 1.0 MiB is not read here: send it in parts.",
        ),
        (
            FileRead::Text {
                name: "big.css".into(),
                bytes: 1024 * 1024 + 1,
                text: "x".into(),
            },
            "This file is 1.0 MiB. A style sheet of more than 1.0 MiB is not read here: send it in parts.",
        ),
        (FileRead::NotText, "This file could not be read as text."),
        (FileRead::Unreadable, "This file could not be read."),
    ] {
        let actions = chosen(&mut rt, read);
        assert!(
            actions.is_empty(),
            "{words}: nothing is told to the app layer"
        );
        assert_eq!(
            shown(&rt, "import-text"),
            CSS,
            "{words}: the field is as it was"
        );
        assert_eq!(note(&rt).as_deref(), Some(words));
    }
    assert!(io(&rt).import_source.is_none());
}

#[test]
fn the_name_of_a_file_is_cleaned_by_the_app_layer_and_drawn_as_it_comes() {
    let mut rt = opened();
    chosen(
        &mut rt,
        FileRead::Text {
            name: "a\u{202e}b\u{200b}.css".into(),
            bytes: 10,
            text: CSS.into(),
        },
    );
    let said = note(&rt).expect("the note");
    assert_eq!(
        meldframe_text::first_hidden(&said, true),
        None,
        "{said:?} holds a hidden character"
    );
    assert_eq!(said, "Read ab.css (10 bytes). Check it, then import.");
    // A name that is nothing once cleaned is said as the word for one.
    chosen(
        &mut rt,
        FileRead::Text {
            name: "\u{200b}\u{202e}".into(),
            bytes: 10,
            text: CSS.into(),
        },
    );
    assert_eq!(
        note(&rt).as_deref(),
        Some("Read (no name) (10 bytes). Check it, then import.")
    );
}

/// A host that brings the panel in step with the app layer before it has handed over the actions of a file it read: the result of the
/// import that was applied is still there, and the file's text must not be taken for the text of that import.
#[test]
fn a_file_read_while_the_result_of_an_applied_import_is_still_shown_is_not_cleared_by_it() {
    let mut rt = opened();
    paste(&mut rt, CSS);
    click(&mut rt, "import-run");
    assert!(element(&rt, "import-title").is_some());
    let mut actions = Vec::new();
    rt.update(|s, _| {
        let ticket = s.ui.begin_choose();
        actions = s.ui.file_read(
            ticket,
            FileRead::Text {
                name: "a.css".into(),
                bytes: 10,
                text: ":root { --other: 1px; }".into(),
            },
        );
        s.ui.sync(s.app.state());
        for a in actions.clone() {
            s.dispatch(a);
        }
    });
    settle(&mut rt);
    assert_eq!(shown(&rt, "import-text"), ":root { --other: 1px; }");
}

#[test]
fn typing_puts_away_the_reason_a_file_was_not_read() {
    let mut rt = opened();
    chosen(&mut rt, FileRead::NotText);
    assert_eq!(
        note(&rt).as_deref(),
        Some("This file could not be read as text.")
    );
    paste(&mut rt, "x");
    assert_eq!(
        note(&rt),
        None,
        "the reason was about the file, not the text"
    );
}

#[test]
fn a_file_that_is_read_puts_away_the_reason_an_earlier_file_was_not() {
    let mut rt = opened();
    chosen(&mut rt, FileRead::Unreadable);
    assert_eq!(note(&rt).as_deref(), Some("This file could not be read."));
    chosen(
        &mut rt,
        FileRead::Text {
            name: "b.css".into(),
            bytes: 10,
            text: CSS.into(),
        },
    );
    assert_eq!(
        note(&rt).as_deref(),
        Some("Read b.css (10 bytes). Check it, then import.")
    );
}
