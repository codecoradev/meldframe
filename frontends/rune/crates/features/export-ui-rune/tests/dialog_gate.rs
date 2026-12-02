//! The gate of Copy and Save against what the dialog holds now: the buttons are disabled when the dialog has no file to take (an
//! error, or a file text that is empty), and a line the last copy said does not stay under an error that came after it.

mod common;

use common::dialogs::*;
use common::live::*;
use common::*;
use meldframe_ui_rune::bound::Theme;

/// The dialog of a file the app layer built, drawn as it would be if the file text were empty and there were no error: a state the app
/// layer does not make, so the window draws it in place of the app layer's.
#[test]
fn copy_and_save_are_disabled_for_a_dialog_with_no_error_and_an_empty_file_text() {
    let mut rt = opened();
    for key in ["export-copy", "export-save"] {
        assert!(
            element(&rt, key).unwrap().focusable,
            "{key} works with a file"
        );
    }
    let mut export = rt.state.app.state().export.clone();
    let d = export.dialog.as_mut().expect("a dialog");
    d.html.clear();
    d.css.clear();
    assert!(d.error.is_none());
    rt.update(|s, _| s.drawn = Some(export));
    settle(&mut rt);
    for key in ["export-copy", "export-save"] {
        assert!(
            !element(&rt, key).unwrap().focusable,
            "{key} is disabled when there is nothing to take"
        );
    }
}

/// The frame of 15 texts, 12 of 20,000 characters and 3 short ones: the export is just under what it may make (256 KiB), and 20,000
/// characters in each of the short ones put it past that.
fn nearly_too_large() -> LiveRt {
    let mut nodes = vec![frame("f1", "Big", 600.0, 400.0)];
    for i in 0..15 {
        let mut t = text_node(&format!("t{i}"), "f1", "Long text");
        t.text = if i < 12 {
            "x".repeat(20_000)
        } else {
            "Hi".into()
        };
        nodes.push(t);
    }
    let mut rt = live_dialog(Theme::Dark, nodes);
    select(&mut rt, &["f1"]);
    press(&mut rt, "export-html");
    rt
}

fn error(rt: &LiveRt) -> bool {
    rt.state
        .app
        .state()
        .export
        .dialog
        .as_ref()
        .unwrap()
        .error
        .is_some()
}

/// A line the last copy said ("Big.html copied.") is about a file that is gone once an agent's change makes the frame too large.
#[test]
fn a_new_error_clears_the_line_the_last_copy_said() {
    let mut rt = nearly_too_large();
    assert!(!error(&rt), "the fixture has a file");
    press(&mut rt, "export-copy");
    assert_eq!(
        under(&rt, "export-said").as_deref(),
        Some("Big.html copied.")
    );
    for i in 12..15 {
        remote_update(
            &mut rt,
            "agent:claude",
            &format!("t{i}"),
            serde_json::json!({"text": "x".repeat(20_000)}),
        );
    }
    assert!(error(&rt), "the change made the file too large");
    assert_eq!(under(&rt, "export-said"), None, "the old line is gone");
    assert_eq!(rt.state.ui.view_for("f1").said, None);
}
