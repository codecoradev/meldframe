//! A file the host reads for the Import variables dialog can answer late: the person may have typed, pressed Clear or closed the dialog
//! while the chooser was open. The ticket the press made (`PanelUi::begin_choose`) goes stale then, and the late answer changes nothing
//! and sends nothing, as the web copy's `latest()` and `cancel()` make a late read do nothing (`packages/web-variables-io/src/importflow.ts`).

mod common;

use common::import::*;
use common::*;
use meldframe_app::Action;
use variables_ui_rune::{FileRead, Ticket};

fn file() -> FileRead {
    FileRead::Text {
        name: "colors.css".into(),
        bytes: 40,
        text: ":root { --from-file: 1px; }".into(),
    }
}

/// The ticket of the latest press on Choose a file.
fn ticket(rt: &Rt) -> Ticket {
    rt.state.ticket.expect("Choose a file was pressed")
}

/// The chooser answers with `ticket`: the host hands the answer to the panel and gives the app layer what comes back.
fn answer(rt: &mut Rt, ticket: Ticket, read: FileRead) -> usize {
    let mut n = 0;
    rt.update(|s, _| {
        let actions = s.ui.file_read(ticket, read);
        n = actions.len();
        for a in actions {
            s.dispatch(a);
        }
    });
    settle(rt);
    n
}

fn sent_source(rt: &Rt) -> bool {
    rt.state
        .sent
        .iter()
        .any(|a| matches!(a, Action::ChooseVariablesImportSource { .. }))
}

fn note_is_empty(rt: &Rt) -> bool {
    let root = must(rt, "import-note").path;
    !rt.elements()
        .iter()
        .any(|e| e.path.starts_with(&format!("{root}/")) && e.text.is_some())
}

#[test]
fn a_read_that_is_still_current_fills_the_field_and_names_the_file() {
    let mut rt = opened();
    click(&mut rt, "import-choose");
    let t = ticket(&rt);
    assert_eq!(answer(&mut rt, t, file()), 1);
    assert_eq!(shown(&rt, "import-text"), ":root { --from-file: 1px; }");
    assert!(sent_source(&rt));
    assert!(io(&rt).import_source.is_some());
}

#[test]
fn typing_while_the_chooser_is_open_keeps_what_was_typed() {
    let mut rt = opened();
    click(&mut rt, "import-choose");
    let t = ticket(&rt);
    paste(&mut rt, "typed by hand");
    assert_eq!(
        answer(&mut rt, t, file()),
        0,
        "a late read tells the app layer nothing"
    );
    assert_eq!(shown(&rt, "import-text"), "typed by hand");
    assert!(!sent_source(&rt));
    assert!(io(&rt).import_source.is_none());
    assert!(note_is_empty(&rt));
}

#[test]
fn clear_while_the_chooser_is_open_leaves_the_field_empty() {
    let mut rt = opened();
    paste(&mut rt, CSS);
    click(&mut rt, "import-choose");
    let t = ticket(&rt);
    click(&mut rt, "import-clear");
    assert_eq!(answer(&mut rt, t, file()), 0);
    assert_eq!(shown(&rt, "import-text"), "");
    assert!(!sent_source(&rt));
    assert!(io(&rt).import_source.is_none());
}

#[test]
fn closing_the_dialog_while_the_chooser_is_open_sends_nothing_into_a_closed_dialog() {
    let mut rt = opened();
    paste(&mut rt, CSS);
    click(&mut rt, "import-choose");
    let t = ticket(&rt);
    click(&mut rt, "import-close");
    assert!(!io(&rt).import_open);
    assert_eq!(answer(&mut rt, t, file()), 0);
    assert!(!sent_source(&rt));
    assert!(io(&rt).import_source.is_none());
    // The text of the dialog stays when it closes, and the late read did not replace it.
    act(&mut rt, Action::OpenVariablesImport {});
    assert_eq!(shown(&rt, "import-text"), CSS);
    // A read that was begun before the close does not fill the dialog when it opens again, either.
    assert_eq!(answer(&mut rt, t, file()), 0);
    assert_eq!(shown(&rt, "import-text"), CSS);
}

#[test]
fn a_close_that_the_app_layer_made_is_a_close_too() {
    let mut rt = opened();
    click(&mut rt, "import-choose");
    let t = ticket(&rt);
    act(&mut rt, Action::CloseVariablesImport {});
    assert_eq!(answer(&mut rt, t, file()), 0);
    assert!(!sent_source(&rt));
}

#[test]
fn a_second_press_supersedes_the_first_and_only_the_latest_read_counts() {
    let mut rt = opened();
    click(&mut rt, "import-choose");
    let first = ticket(&rt);
    click(&mut rt, "import-choose");
    let second = ticket(&rt);
    assert_ne!(first, second);
    assert_eq!(answer(&mut rt, first, file()), 0);
    assert_eq!(shown(&rt, "import-text"), "");
    assert_eq!(answer(&mut rt, second, file()), 1);
    assert_eq!(shown(&rt, "import-text"), ":root { --from-file: 1px; }");
}

#[test]
fn a_late_read_that_failed_does_not_put_a_reason_in_the_note() {
    let mut rt = opened();
    click(&mut rt, "import-choose");
    let t = ticket(&rt);
    paste(&mut rt, "x");
    for read in [
        FileRead::TooLarge { bytes: 5_000_000 },
        FileRead::NotText,
        FileRead::Unreadable,
    ] {
        assert_eq!(answer(&mut rt, t, read), 0);
        assert!(note_is_empty(&rt));
    }
}

#[test]
fn an_applied_import_ends_a_read_that_began_before_it() {
    let mut rt = opened();
    paste(&mut rt, CSS);
    click(&mut rt, "import-choose");
    let t = ticket(&rt);
    click(&mut rt, "import-run");
    assert_eq!(answer(&mut rt, t, file()), 0);
    assert_eq!(
        shown(&rt, "import-text"),
        "",
        "the field started again and the late file did not fill it"
    );
}

#[test]
fn an_answer_uses_its_ticket_up_so_a_second_answer_changes_nothing() {
    let mut rt = opened();
    click(&mut rt, "import-choose");
    let t = ticket(&rt);
    assert_eq!(answer(&mut rt, t, file()), 1);
    let other = FileRead::Text {
        name: "other.css".into(),
        bytes: 5,
        text: ":root { --other: 2px; }".into(),
    };
    assert_eq!(answer(&mut rt, t, other), 0);
    assert_eq!(shown(&rt, "import-text"), ":root { --from-file: 1px; }");
}

#[test]
fn a_read_that_was_refused_uses_its_ticket_up_too() {
    for (name, refused) in [
        ("unreadable", FileRead::Unreadable),
        ("not text", FileRead::NotText),
        ("too large", FileRead::TooLarge { bytes: 5_000_000 }),
    ] {
        let mut rt = opened();
        click(&mut rt, "import-choose");
        let t = ticket(&rt);
        assert_eq!(
            answer(&mut rt, t, refused),
            0,
            "{name}: nothing is told to the app layer"
        );
        assert!(!note_is_empty(&rt), "{name}: the reason is in the note");
        // The same ticket answers again with a file that was read: it changes nothing.
        assert_eq!(
            answer(&mut rt, t, file()),
            0,
            "{name}: the ticket was used up"
        );
        assert_eq!(
            shown(&rt, "import-text"),
            "",
            "{name}: the field is as it was"
        );
        assert!(!sent_source(&rt), "{name}");
        assert!(io(&rt).import_source.is_none(), "{name}");
    }
}
