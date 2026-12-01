//! The words and the display rules of the dialog, for the cases a frame of a test file does not reach: a size at each edge of its
//! unit, the preview of a file that is long, has long lines, or is empty, and the rows of a report whose node has no name.

use export_ui_rune::words::{
    copy_failed, finding_rows, preview_of, review_text, save_failed, size_text,
};
use meldframe_app_model::ExportFinding;
use meldframe_io_core::IoError;

#[test]
fn a_size_is_said_in_bytes_kib_or_mib_to_a_tenth_and_never_as_zero_when_it_is_not_known() {
    for (bytes, words) in [
        (Some(0), "0 bytes"),
        (Some(1), "1 byte"),
        (Some(1023), "1023 bytes"),
        (Some(1024), "1.0 KiB"),
        (Some(1536), "1.5 KiB"),
        (Some(1075), "1.0 KiB"),
        (Some(1127), "1.1 KiB"),
        (Some(262_144), "256.0 KiB"),
        // 1,048,575 bytes is 1,023.999 KiB: it rounds to 1,024.0 KiB, which reads 1.0 MiB.
        (Some(1_048_575), "1.0 MiB"),
        (Some(1_048_576), "1.0 MiB"),
        (Some(1_572_864), "1.5 MiB"),
        (None, "Unknown size"),
    ] {
        assert_eq!(size_text(bytes), words, "{bytes:?}");
    }
}

#[test]
fn the_preview_is_the_first_lines_without_an_empty_one_for_the_last_line_break_and_says_how_many_there_are()
 {
    let p = preview_of("a\nb\nc\n");
    assert_eq!(
        (p.lines.as_slice(), p.total, p.shortened),
        (&["a", "b", "c"].map(String::from)[..], 3, false)
    );
    let p = preview_of("a\n\nb");
    assert_eq!(p.lines, ["a", "", "b"], "an empty line in the middle stays");
    let p = preview_of("");
    assert_eq!((p.lines.len(), p.total), (0, 0));
    // The caps are written out here as the numbers the note and the web copy state (400 lines): a test that imported the constant
    // would follow it when it changes.
    let long: String = (1..=425).map(|i| format!("line {i}\n")).collect();
    let p = preview_of(&long);
    assert_eq!(p.lines.len(), 400);
    assert_eq!(p.total, 425);
    assert_eq!(p.lines.last().unwrap(), "line 400");
    let exactly: String = (1..=400).map(|i| format!("line {i}\n")).collect();
    let p = preview_of(&exactly);
    assert_eq!((p.lines.len(), p.total), (400, 400));
    let one_more: String = (1..=401).map(|i| format!("line {i}\n")).collect();
    assert_eq!(preview_of(&one_more).lines.len(), 400);
}

#[test]
fn a_long_line_is_cut_in_the_preview_with_an_ellipsis_and_a_short_one_is_not() {
    let exact = "x".repeat(400);
    let p = preview_of(&exact);
    assert_eq!((p.lines[0].as_str(), p.shortened), (exact.as_str(), false));
    let over = "y".repeat(401);
    let p = preview_of(&over);
    assert!(p.shortened);
    assert_eq!(
        p.lines[0].chars().count(),
        401,
        "400 characters and the ellipsis"
    );
    assert_eq!(p.lines[0], format!("{}…", "y".repeat(400)));
    // It counts characters and not bytes: 400 four-byte characters are not over.
    let wide = "\u{1f300}".repeat(400);
    assert!(!preview_of(&wide).shortened);
}

#[test]
fn the_review_note_is_none_for_nothing_waiting_unknown_for_a_count_not_known_and_counts_one_in_the_singular()
 {
    assert_eq!(review_text(Some(0)), None);
    assert!(
        review_text(None)
            .unwrap()
            .starts_with("It is not known whether agent work")
    );
    assert_eq!(
        review_text(Some(1)).unwrap(),
        "1 batch is not reviewed yet. Export anyway or review first."
    );
    assert_eq!(
        review_text(Some(2)).unwrap(),
        "2 batches are not reviewed yet. Export anyway or review first."
    );
}

fn finding(code: &str, node: Option<&str>, name: Option<&str>) -> ExportFinding {
    ExportFinding {
        code: code.into(),
        node: node.map(String::from),
        node_name: name.map(String::from),
        message: format!("{code} message"),
    }
}

#[test]
fn a_report_row_names_the_node_by_its_name_else_its_id_else_the_file_and_keeps_its_identity() {
    let rows = finding_rows(&[
        finding("on_text", Some("t1"), Some("Hero Title")),
        finding("on_text", Some("t2"), None),
        finding("on_text", Some("t3"), Some("")),
        finding("text_size_estimated", None, None),
    ]);
    assert_eq!(
        rows.iter().map(|r| r.node.as_str()).collect::<Vec<_>>(),
        ["Hero Title", "t2", "t3", "This file"]
    );
    assert_eq!(
        rows.iter().map(|r| r.identity.as_str()).collect::<Vec<_>>(),
        [
            "on_text:t1",
            "on_text:t2",
            "on_text:t3",
            "text_size_estimated:"
        ],
        "what a row is, never where it stands"
    );
    assert_eq!(rows[0].code, "on_text");
    assert_eq!(rows[0].message, "on_text message");
}

#[test]
fn every_failure_of_the_platform_has_its_own_words_for_a_copy_and_for_a_save() {
    let all = [IoError::Unavailable, IoError::Refused, IoError::Failed];
    let copy: Vec<_> = all.map(copy_failed).to_vec();
    let save: Vec<_> = all.map(save_failed).to_vec();
    for words in [&copy, &save] {
        let mut sorted = words.clone();
        sorted.sort();
        sorted.dedup();
        assert_eq!(sorted.len(), 3, "{words:?}");
    }
}
