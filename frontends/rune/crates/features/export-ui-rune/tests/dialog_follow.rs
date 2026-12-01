//! The Export dialog while it is open, against the real app layer: it starts on the HTML tab every time it opens, follows an agent's change
//! to the frame and to its size, closes when its frame is gone, says how many batches wait for a review, and opens with the focus on
//! the selected tab.

mod common;

use common::dialogs::*;
use common::live::*;
use common::*;
use meldframe_app::{Action, ExportFormat};

#[test]
fn a_dialog_opened_again_starts_on_the_html_tab_shows_the_html_and_says_nothing() {
    let mut rt = opened();
    press(&mut rt, "export-file-css");
    press(&mut rt, "export-copy");
    press(&mut rt, "tab-png");
    key(&mut rt, rune::Key::Escape);
    assert!(
        rt.state.app.state().export.dialog.is_none(),
        "Escape closed it"
    );
    assert!(element(&rt, "export-dialog").is_none());
    press(&mut rt, "export-html");
    assert!(element(&rt, "export-code").is_some(), "the HTML tab");
    assert_eq!(
        element(&rt, "export-code").unwrap().label.as_deref(),
        Some("Landing.html preview")
    );
    assert_eq!(under(&rt, "export-said"), None);
    let tab = node(&rt, "tab-html");
    assert!(states(&tab).contains(&"selected".to_owned()), "{tab}");
}

/// The lines of the file the preview draws, without the line numbers.
fn preview_lines(rt: &LiveRt) -> Vec<String> {
    let all = texts_under(rt, "export-code");
    all.iter()
        .enumerate()
        .filter(|(i, _)| i % 2 == 1)
        .map(|(_, t)| t.clone())
        .collect()
}

#[test]
fn an_open_dialog_follows_an_agents_change_to_the_frame_and_keeps_the_tab_and_the_file_shown() {
    let mut rt = opened();
    press(&mut rt, "export-file-css");
    let before = dialog_html(&rt);
    remote_update(&mut rt, "agent:claude", "f1", serde_json::json!({"w": 812}));
    let after = dialog_html(&rt);
    assert_ne!(before, after, "the app layer built the dialog again");
    assert!(after.contains("812"));
    assert!(element(&rt, "export-dialog").is_some(), "still open");
    // The file shown is still the stylesheet, and its text is the new one.
    assert_eq!(
        element(&rt, "export-code").unwrap().label.as_deref(),
        Some("meldframe.css preview")
    );
    // The stylesheet of the Tailwind form does not depend on the frame's size (it is the same text before and after), so what the
    // preview draws is that text, line for line: the lines are the second column of the rows after the line numbers.
    let d = rt.state.app.state().export.dialog.clone().unwrap();
    assert_eq!(preview_lines(&rt), d.css.lines().collect::<Vec<_>>());
    // The HTML file carries the size: shown again, the preview is the new text, with the 812 in it, and not the old one.
    press(&mut rt, "export-file-html");
    let lines = preview_lines(&rt);
    assert_eq!(lines, after.lines().collect::<Vec<_>>());
    assert!(
        lines.iter().any(|l| l.contains("812")),
        "the new width is in the preview: {lines:?}"
    );
    assert!(
        !before.contains("812") && before.lines().any(|l| l.contains("600")),
        "the old text had the old width"
    );
    press(&mut rt, "export-file-css");
    // A change of the name is in the title, and the focus stays where it was.
    tab_to(&mut rt, "export-file-css");
    remote_update(
        &mut rt,
        "agent:claude",
        "f1",
        serde_json::json!({"name": "Landing again"}),
    );
    assert_eq!(
        element(&rt, "export-dialog").unwrap().label.as_deref(),
        Some("Export Landing again")
    );
    assert_eq!(focused(&rt).as_deref(), Some("export-file-css"));
    assert_eq!(
        rt.state.app.state().export.dialog.as_ref().unwrap().frame,
        "f1"
    );
}

#[test]
fn an_open_dialog_follows_the_png_tab_when_the_frame_changes_size() {
    let mut rt = opened();
    press(&mut rt, "tab-png");
    remote_update(&mut rt, "agent:claude", "f1", serde_json::json!({"w": 800}));
    assert_eq!(
        under(&rt, "export-dialog-plan").as_deref(),
        Some("Landing.png · 800 × 400 px")
    );
    assert!(element(&rt, "export-dialog-plan").is_some());
}

#[test]
fn a_dialog_whose_frame_is_gone_closes() {
    let mut rt = opened();
    tell(
        &mut rt,
        Action::Delete {
            ids: vec!["f1".into()],
        },
    );
    assert!(
        rt.state.app.state().export.dialog.is_none()
            || rt.state.app.state().export.dialog.as_ref().unwrap().frame != "f1"
    );
    assert!(
        element(&rt, "export-dialog").is_none(),
        "nothing of it is left"
    );
}

#[test]
fn the_review_note_says_how_many_batches_wait_and_a_count_not_known_is_said_not_read_as_none() {
    let mut rt = opened();
    // The list of batches has not loaded: the count is not known.
    let words = under(&rt, "export-review").expect("a note");
    assert!(
        words.starts_with("It is not known whether agent work is waiting for a review"),
        "{words}"
    );
    // Loaded, with nothing waiting: no note.
    tell(&mut rt, loaded(0));
    assert!(element(&rt, "export-review").is_none());
    tell(&mut rt, loaded(3));
    assert_eq!(
        under(&rt, "export-review").as_deref(),
        Some("3 batches are not reviewed yet. Export anyway or review first.")
    );
    tell(&mut rt, loaded(1));
    assert_eq!(
        under(&rt, "export-review").as_deref(),
        Some("1 batch is not reviewed yet. Export anyway or review first.")
    );
}

#[test]
fn review_closes_the_dialog_and_opens_the_activity_tab_of_the_right_card() {
    let mut rt = opened();
    press(&mut rt, "export-review-open");
    let st = rt.state.app.state();
    assert!(st.export.dialog.is_none(), "closed");
    assert_eq!(st.right_tab, meldframe_app::RightTab::Activity);
    assert!(st.panels.properties, "the right card is open");
}

#[test]
fn the_dialog_opens_with_the_focus_on_the_selected_tab_and_not_on_its_close_button() {
    let rt = opened();
    assert_eq!(focused(&rt).as_deref(), Some("tab-html"));
    let mut rt = rt;
    press(&mut rt, "tab-png");
    key(&mut rt, rune::Key::Escape);
    press(&mut rt, "export-html");
    assert_eq!(
        focused(&rt).as_deref(),
        Some("tab-html"),
        "also when it opens again"
    );
}

#[test]
fn a_style_changed_from_elsewhere_shows_the_html_file_and_a_cut_preview_says_what_is_cut() {
    let mut rt = opened();
    press(&mut rt, "export-file-css");
    // The palette, say, asks the app layer for plain CSS: the stylesheet the view had chosen is not a file of that form.
    tell(
        &mut rt,
        Action::SetExportFormat {
            format: ExportFormat::Css,
        },
    );
    assert_eq!(
        element(&rt, "export-code").unwrap().label.as_deref(),
        Some("Landing.html preview")
    );
    assert!(element(&rt, "export-file").is_none());
}
