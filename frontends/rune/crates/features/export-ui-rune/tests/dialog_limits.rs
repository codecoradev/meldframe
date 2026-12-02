//! The limits of the Export dialog, against the real app layer: a frame too large for HTML, a preview cut at 400 lines and 400 characters
//! a line, the two Close buttons, the body that scrolls under a dialog that stays inside its window, and a report of many rows.

mod common;

use common::dialogs::*;
use common::live::*;
use common::*;
use meldframe_ui_rune::bound::Theme;

#[test]
fn a_frame_too_large_for_html_shows_the_reason_in_place_of_the_file_and_copy_and_save_cannot_be_used()
 {
    // The export is limited to 256 KiB of output (HTML and stylesheet together): 15 texts of 20,000 characters, the most a text holds,
    // are 300,000 characters.
    let mut nodes = vec![frame("f1", "Huge", 600.0, 400.0)];
    for i in 0..15 {
        let mut t = text_node(&format!("t{i}"), "f1", "Long text");
        t.text = "x".repeat(20_000);
        nodes.push(t);
    }
    let mut rt = live_dialog(Theme::Dark, nodes);
    select(&mut rt, &["f1"]);
    press(&mut rt, "export-html");
    let d = rt.state.app.state().export.dialog.clone().unwrap();
    assert_eq!(
        d.error.as_deref(),
        Some("E_EXPORT_TOO_LARGE"),
        "the fixture is past the limit"
    );
    assert!(element(&rt, "export-code").is_none());
    let said = under(&rt, "export-error").unwrap();
    assert!(
        said.starts_with("This frame is too large to export as HTML: the output would be "),
        "{said}"
    );
    assert!(
        said.ends_with("and the limit is 256.0 KiB. Select a smaller frame."),
        "{said}"
    );
    assert_eq!(element(&rt, "export-error").unwrap().role, "alert");
    for key in ["export-copy", "export-save"] {
        assert!(!element(&rt, key).unwrap().focusable, "{key} is disabled");
    }
    assert!(element(&rt, "export-file").is_none(), "no file to choose");
    assert!(element(&rt, "export-size").is_none(), "no size to say");
    // And a press of a disabled Copy asks for nothing.
    let before = rt.state.sent.len();
    press(&mut rt, "export-copy");
    assert_eq!(rt.state.sent.len(), before);
}

#[test]
fn a_file_of_more_than_400_lines_or_with_a_long_line_says_what_the_preview_cut_and_that_copy_takes_all()
 {
    let mut nodes = vec![frame("f1", "Long", 600.0, 400.0)];
    for i in 0..450 {
        nodes.push(node_of(serde_json::json!({
            "id": format!("r{i}"), "type": "rect", "name": "Card", "parentId": "f1", "x": 1, "y": 1, "w": 10, "h": 10
        })));
    }
    let mut rt = live_dialog(Theme::Dark, nodes);
    select(&mut rt, &["f1"]);
    press(&mut rt, "export-html");
    let total = dialog_html(&rt).lines().count();
    assert!(total > 400, "{total} lines");
    assert_eq!(
        text(&rt, "export-cut").as_deref(),
        Some(&*format!(
            "Showing the first 400 of {total} lines. Copy and Save take all of it."
        ))
    );
    let shown = texts_under(&rt, "export-code").len();
    assert_eq!(shown, 800, "400 lines, each with its number");
    press(&mut rt, "export-copy");
    assert_eq!(
        copied(&rt)[0].lines().count(),
        total,
        "the copy has every line"
    );

    // One long line in a short file.
    let mut t = text_node("t1", "f1", "Wide");
    t.text = "w".repeat(600);
    let mut rt = live_dialog(Theme::Dark, vec![frame("f1", "Short", 600.0, 400.0), t]);
    select(&mut rt, &["f1"]);
    press(&mut rt, "export-html");
    assert_eq!(
        text(&rt, "export-cut").as_deref(),
        Some("Showing every line. Long lines are cut. Copy and Save take all of it.")
    );
    assert!(
        texts_under(&rt, "export-code")
            .iter()
            .any(|l| l.ends_with('…'))
    );
}

#[test]
fn the_close_buttons_of_the_header_and_of_the_footer_both_close_the_dialog_and_so_does_the_png_tabs()
 {
    for close in ["close", "export-close"] {
        let mut rt = opened();
        press(&mut rt, close);
        assert!(rt.state.app.state().export.dialog.is_none(), "{close}");
    }
    let mut rt = opened();
    press(&mut rt, "tab-png");
    press(&mut rt, "export-close");
    assert!(
        rt.state.app.state().export.dialog.is_none(),
        "the PNG tab's Close"
    );
}

/// The contents of a long file scroll in a body of 400 points, and the tabs, the footer and the header stay in view in the dialog.
#[test]
fn the_contents_scroll_in_a_body_of_400_and_the_footer_stays_inside_the_dialog() {
    let rt = opened();
    let body = rect(&rt, "export-body");
    assert_eq!(
        body[3], 400.0,
        "the body is as high as it may be: its contents are taller"
    );
    let dialog = rect(&rt, "export-dialog");
    let inside = |key: &str| {
        let r = rect(&rt, key);
        r[1] >= dialog[1] && r[1] + r[3] <= dialog[1] + dialog[3]
    };
    for key in [
        "export-tabs",
        "export-footer",
        "export-copy",
        "export-save",
        "export-close",
        "close",
    ] {
        assert!(inside(key), "{key} is inside the dialog");
    }
    // What does not fit the body is below it, out of view, and a long report does not make the dialog taller.
    assert!(
        rect(&rt, "export-warnings")[1] > body[1] + body[3],
        "the report is scrolled out of view"
    );
    assert!(
        dialog[3] < 800.0,
        "the dialog fits the smallest window: {}",
        dialog[3]
    );
}

#[test]
fn a_long_report_is_a_list_of_at_most_128_that_scrolls_and_a_row_is_keyed_by_what_it_is() {
    let mut nodes = vec![frame("f1", "Many", 600.0, 400.0)];
    for i in 0..30 {
        nodes.push(text_node(&format!("t{i}"), "f1", &format!("Text {i}")));
    }
    let mut rt = live_dialog(Theme::Dark, nodes);
    select(&mut rt, &["f1"]);
    press(&mut rt, "export-html");
    // The first rows are keyed by the code and the node, whatever their place.
    assert!(element(&rt, "unsupported@on_text:t0").is_some());
    let region = rect(&rt, "export-unsupported");
    assert!(
        region[3] <= 128.0 + 32.0 + 40.0,
        "the list is at most 128 high under its header: {}",
        region[3]
    );
    let label = element(&rt, "export-unsupported").unwrap().label;
    assert_eq!(label.as_deref(), Some("Unsupported properties: 30"));
}
