//! What the Import variables dialog says of an import, from the data of the app layer: the title and the sentences for each status and each
//! refusal, the identity of the lines of a report, the line for what was cut, the reading limit of a file and the help.

use meldframe_app::{
    ImportAt, ImportEntry, ImportEntryKind, ImportReport, ImportStatus, ManageLimits,
    VariableEntity, VariablesImportResult,
};
use variables_ui_rune::{
    READ_CAP, ResultTone, entry_rows, file_problem, file_read_note, import_help, import_words,
    omitted_text,
};

fn result(status: ImportStatus, code: Option<&str>) -> VariablesImportResult {
    VariablesImportResult {
        status,
        code: code.map(str::to_owned),
        at: None,
        bytes: 300_000,
        limit: 262_144,
        max_variables: 50,
        report: None,
    }
}

fn entry(kind: ImportEntryKind, code: &str, name: &str) -> ImportEntry {
    ImportEntry {
        kind,
        code: code.into(),
        name: name.into(),
        message: "m".into(),
    }
}

#[test]
fn an_import_that_was_applied_says_what_was_added_what_was_left_out_and_that_one_undo_takes_it_back()
 {
    let limits = ManageLimits::default();
    let mut r = result(ImportStatus::Imported, None);
    // No report: the counts are not known and are not drawn as zero.
    let w = import_words(&r, &limits);
    assert_eq!((w.tone, w.title), (ResultTone::Ok, "Imported"));
    assert_eq!(
        w.lines,
        [
            "The variables were added. The counts of what was added are not known.",
            "One undo takes the whole import back."
        ]
    );
    r.report = Some(ImportReport {
        collections: 1,
        modes: 2,
        variables: 1_234,
        colors: 1,
        numbers: 1_233,
        aliases: 0,
        skipped: 1,
        ..ImportReport::default()
    });
    let w = import_words(&r, &limits);
    assert_eq!(
        w.lines,
        [
            "1 collection, 2 modes and 1,234 variables were added: 1 colour and 1,233 numbers, 0 aliases among them.",
            "1 custom property was left out, and the report below says why.",
            "One undo takes the whole import back."
        ]
    );
    r.report.as_mut().unwrap().skipped = 3;
    assert_eq!(
        import_words(&r, &limits).lines[1],
        "3 custom properties were left out, and the report below says why."
    );
    r.report.as_mut().unwrap().skipped = 0;
    assert_eq!(
        import_words(&r, &limits).lines.len(),
        2,
        "nothing left out, nothing said"
    );
}

#[test]
fn a_text_with_no_variable_says_so_and_points_to_the_report_only_when_it_has_lines() {
    let limits = ManageLimits::default();
    let mut r = result(ImportStatus::Nothing, None);
    let w = import_words(&r, &limits);
    assert_eq!(
        (w.tone, w.title),
        (ResultTone::Neutral, "Nothing to import")
    );
    assert_eq!(w.lines.len(), 1);
    r.report = Some(ImportReport::default());
    assert_eq!(
        import_words(&r, &limits).lines.len(),
        1,
        "an empty report is not pointed to"
    );
    r.report.as_mut().unwrap().entries = vec![entry(ImportEntryKind::Skipped, "c", "n")];
    assert_eq!(
        import_words(&r, &limits).lines[1],
        "The report below says what was skipped."
    );
}

#[test]
fn each_refusal_says_what_it_is_in_the_numbers_the_app_layer_gave() {
    let limits = ManageLimits::default();
    let say = |code: &str, at: Option<ImportAt>| {
        let mut r = result(ImportStatus::Refused, Some(code));
        r.at = at;
        let w = import_words(&r, &limits);
        assert_eq!(
            (w.tone, w.title),
            (ResultTone::Error, "Nothing was imported")
        );
        w.lines.join(" ")
    };
    assert_eq!(
        say("empty_text", None),
        "There is no text to import. Paste CSS into the field or choose a file."
    );
    assert_eq!(
        say("E_IMPORT_TOO_LARGE", None),
        "This text is 293.0 KiB and an import reads at most 256.0 KiB. Send the style sheet in parts."
    );
    let at = |entity| {
        Some(ImportAt {
            entity,
            name: "brand".into(),
        })
    };
    for code in ["E_DUPLICATE_ID", "E_DUPLICATE_NAME"] {
        for (entity, word) in [
            (VariableEntity::Collection, "collection"),
            (VariableEntity::Mode, "mode"),
            (VariableEntity::Variable, "variable"),
        ] {
            let said = say(code, at(entity));
            assert!(
                said.starts_with(&format!("The {word} brand is already in this file.")),
                "{said}"
            );
        }
    }
    assert!(
        say("E_DUPLICATE_ID", None).starts_with("Something in this text is already in this file.")
    );
    assert_eq!(
        say("E_IMPORT_TOO_MANY", None),
        "This text has more than 50 variables and the dialog imports at most 50 at a time, so that every change reaches the server. Split the text, or ask your agent to import it with the tool import_tokens, which reads the same CSS in parts."
    );
    // The limits are the app layer's (`ManageLimits`), 32 collections, 16 modes and 5,000 variables.
    assert_eq!(
        say("E_TOO_MANY_ENTRIES", None),
        "Adding this would go over a limit of the file: at most 32 collections, 16 modes in a collection and 5,000 variables. Remove some first, or import less."
    );
    assert!(say("outbox_full", None).starts_with("Too many changes are waiting for the server"));
    assert_eq!(
        say("E_UNKNOWN", None),
        "The change was not made (E_UNKNOWN)."
    );
}

#[test]
fn the_lines_of_a_report_have_an_identity_and_a_second_identical_line_has_its_own() {
    let list = [
        entry(ImportEntryKind::Skipped, "import_skipped", "--a"),
        entry(ImportEntryKind::Skipped, "import_skipped", "--b"),
        entry(ImportEntryKind::Skipped, "import_skipped", "--a"),
        entry(ImportEntryKind::Converted, "import_skipped", "--a"),
    ];
    let ids: Vec<String> = entry_rows(&list).into_iter().map(|r| r.identity).collect();
    assert_eq!(
        ids,
        [
            "import_skipped:--a",
            "import_skipped:--b",
            "import_skipped~2:--a",
            "import_skipped~3:--a"
        ]
    );
    assert_eq!(omitted_text(0), None);
    assert_eq!(omitted_text(1).as_deref(), Some("1 more line not listed."));
    assert_eq!(
        omitted_text(1_200).as_deref(),
        Some("1,200 more lines not listed.")
    );
}

#[test]
fn a_file_is_read_up_to_the_cap_and_the_help_names_the_limit_it_was_given() {
    assert_eq!(READ_CAP, 1024 * 1024);
    assert_eq!(
        file_problem(READ_CAP),
        None,
        "a file of exactly the cap is read"
    );
    assert_eq!(
        file_problem(READ_CAP + 1).as_deref(),
        Some(
            "This file is 1.0 MiB. A style sheet of more than 1.0 MiB is not read here: send it in parts."
        )
    );
    assert_eq!(
        file_read_note("", 1),
        "Read (no name) (1 byte). Check it, then import."
    );
    let help = import_help(25);
    assert!(
        help[1].starts_with("At most 25 variables at a time"),
        "{}",
        help[1]
    );
    assert!(help[1].contains("import_tokens"));
}
