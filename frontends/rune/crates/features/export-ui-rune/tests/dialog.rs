//! The Export dialog against the real app layer (E8.3.7): what it shows of the frame the app layer built it for, the style and the
//! file, the PNG tab, Copy and Save through the adapters (and what each says when the platform cannot), the review note, a dialog that
//! opens again starting on the HTML tab, and a dialog that follows an agent's change.

mod common;

use common::dialogs::*;
use common::live::*;
use common::*;
use meldframe_app::{Effect, ExportFormat, RasterSink};
use meldframe_ui_rune::bound::{Colour, Theme};

#[test]
fn the_dialog_opens_on_the_frame_with_its_name_its_description_and_the_html_the_app_layer_built() {
    let rt = opened();
    let d = element(&rt, "export-dialog").expect("the dialog");
    assert_eq!(d.label.as_deref(), Some("Export Landing"));
    assert_eq!(
        d.description.as_deref(),
        Some("Export the frame Landing as HTML or as a PNG image. Your file is not changed.")
    );
    let code = element(&rt, "export-code").expect("the preview");
    assert_eq!(code.label.as_deref(), Some("Landing.html preview"));
    assert!(
        code.focusable,
        "a region that scrolls is reachable by keyboard"
    );
    let lines = texts_under(&rt, "export-code");
    let html = dialog_html(&rt);
    assert_eq!(
        lines[1],
        html.lines().next().unwrap(),
        "the first line is the file's first line: {lines:?}"
    );
    assert!(html.starts_with("<!doctype html>"));
    // Line numbers are drawn, and are not words of the accessibility tree.
    assert_eq!(lines[0], "1");
    assert!(
        !rt.accessibility_json()
            .to_string()
            .contains("\"name\":\"1\"")
    );
}

#[test]
fn the_report_names_what_the_export_left_out_by_node_and_code() {
    let rt = opened();
    let rows = texts_under(&rt, "export-unsupported");
    assert!(rows.iter().any(|t| t == "Hero Title"), "{rows:?}");
    assert!(rows.iter().any(|t| t == "on_text"), "{rows:?}");
    assert_eq!(rows[0], "Unsupported properties");
    let region = element(&rt, "export-unsupported").unwrap();
    assert_eq!(region.role, "region");
    assert_eq!(
        region.label.as_deref(),
        Some("Unsupported properties: 1"),
        "the count is in the name"
    );
}

#[test]
fn the_png_tab_has_the_dialogs_own_scale_and_plan_and_exports_the_dialogs_frame_not_the_selection()
{
    let mut rt = live_dialog(
        Theme::Dark,
        vec![
            frame("landing", "Landing", 600.0, 400.0),
            card("r1", "landing"),
        ],
    );
    select(&mut rt, &["landing"]);
    press(&mut rt, "export-html");
    press(&mut rt, "tab-png");
    let selected = |rt: &LiveRt, tab: &str| states(&node(rt, tab)).contains(&"selected".to_owned());
    assert!(
        selected(&rt, "tab-png") && !selected(&rt, "tab-html"),
        "the PNG tab is the selected one"
    );
    assert!(
        element(&rt, "export-code").is_none(),
        "the HTML is not drawn"
    );
    assert_eq!(
        under(&rt, "export-dialog-plan").as_deref(),
        Some("Landing.png · 600 × 400 px")
    );
    press(&mut rt, "export-dialog-scale-2");
    assert_eq!(
        under(&rt, "export-dialog-plan").as_deref(),
        Some("Landing@2x.png · 1200 × 800 px")
    );
    // The selection moves on to another node: the dialog keeps its frame, and so does the PNG it exports.
    select(&mut rt, &["r1"]);
    assert!(
        element(&rt, "export-section").is_none(),
        "the section follows the selection"
    );
    assert_eq!(
        under(&rt, "export-dialog-plan").as_deref(),
        Some("Landing@2x.png · 1200 × 800 px")
    );
    press(&mut rt, "export-dialog-png");
    let raster: Vec<_> = rt
        .state
        .effects
        .iter()
        .filter_map(|e| match e {
            Effect::Raster {
                file,
                width,
                height,
                to,
                ..
            } => Some((file.clone(), *width, *height, to.clone())),
            _ => None,
        })
        .collect();
    assert_eq!(
        raster,
        [(
            Some("Landing@2x.png".to_owned()),
            1200,
            800,
            RasterSink::Download {}
        )]
    );
    assert_eq!(
        rt.state.sent.last().map(String::as_str),
        Some("Png { op: Export { id: \"landing\", to: Download } }")
    );
}

#[test]
fn a_frame_too_large_for_the_scale_cannot_be_exported_from_the_dialog_either() {
    let mut rt = live_dialog(Theme::Dark, vec![frame("big", "Wide", 1440.0, 900.0)]);
    select(&mut rt, &["big"]);
    press(&mut rt, "export-html");
    press(&mut rt, "tab-png");
    press(&mut rt, "export-dialog-scale-4");
    let words = under(&rt, "export-dialog-plan").unwrap();
    assert!(
        words.starts_with("At 4x the image would be 5760 × 3600 px"),
        "{words}"
    );
    assert!(
        words.ends_with("The largest scale that fits is 3x (4320 × 2700 px)."),
        "{words}"
    );
    assert!(!element(&rt, "export-dialog-png").unwrap().focusable);
    let before = rt.state.effects.len();
    press(&mut rt, "export-dialog-png");
    assert_eq!(rt.state.effects.len(), before);
}

#[test]
fn the_style_asks_the_app_layer_for_plain_css_and_the_second_file_goes_with_the_tailwind_form() {
    let mut rt = opened();
    assert!(
        element(&rt, "export-file").is_some(),
        "the Tailwind form has a stylesheet to show"
    );
    press(&mut rt, "export-style-css");
    let checked = |rt: &LiveRt, key: &str| states(&node(rt, key)).contains(&"checked".to_owned());
    assert!(
        checked(&rt, "export-style-css") && !checked(&rt, "export-style-tailwind"),
        "the chosen style is Plain CSS"
    );
    assert_eq!(
        rt.state.sent.last().map(String::as_str),
        Some("Format(Css)")
    );
    assert_eq!(
        rt.state.app.state().export.dialog.as_ref().unwrap().format,
        ExportFormat::Css
    );
    assert_eq!(
        rt.state.app.state().export.dialog.as_ref().unwrap().format,
        ExportFormat::Css
    );
    assert!(
        element(&rt, "export-file").is_none(),
        "plain CSS has no second file"
    );
    assert!(dialog_html(&rt).contains("<style"), "its styles are inline");
    assert!(
        texts_under(&rt, "export-code")
            .iter()
            .any(|l| l.contains("<style"))
    );
    press(&mut rt, "export-style-tailwind");
    assert!(element(&rt, "export-file").is_some());
}

#[test]
fn the_file_shown_is_the_one_copied_and_saved_and_the_style_puts_the_html_back() {
    let mut rt = opened();
    press(&mut rt, "export-file-css");
    let d = rt.state.app.state().export.dialog.clone().unwrap();
    assert_eq!(
        element(&rt, "export-code").unwrap().label.as_deref(),
        Some("meldframe.css preview")
    );
    press(&mut rt, "export-copy");
    assert_eq!(
        copied(&rt),
        std::slice::from_ref(&d.css),
        "the whole stylesheet"
    );
    assert_eq!(
        under(&rt, "export-said").as_deref(),
        Some("meldframe.css copied.")
    );
    press(&mut rt, "export-save");
    assert_eq!(
        saved(&rt),
        [(
            "meldframe.css".to_owned(),
            "text/css".to_owned(),
            d.css.into_bytes()
        )]
    );
    assert_eq!(
        under(&rt, "export-said").as_deref(),
        Some("meldframe.css saved.")
    );
    // Showing the other file forgets what was said, and so does a change of the style.
    press(&mut rt, "export-file-html");
    assert_eq!(under(&rt, "export-said"), None);
    press(&mut rt, "export-copy");
    assert!(under(&rt, "export-said").is_some());
    press(&mut rt, "export-file-css");
    press(&mut rt, "export-style-css");
    assert_eq!(under(&rt, "export-said"), None);
    assert_eq!(
        element(&rt, "export-code").unwrap().label.as_deref(),
        Some("Landing.html preview")
    );
    // Back to the Tailwind form, the HTML is what shows: the file chosen before the style changed was forgotten.
    press(&mut rt, "export-style-tailwind");
    assert_eq!(
        element(&rt, "export-code").unwrap().label.as_deref(),
        Some("Landing.html preview")
    );
}

#[test]
fn copy_puts_the_whole_html_on_the_clipboard_and_save_hands_the_dialog_its_name_its_type_and_its_bytes()
 {
    let mut rt = opened();
    press(&mut rt, "export-copy");
    let html = dialog_html(&rt);
    assert_eq!(copied(&rt), std::slice::from_ref(&html));
    assert_eq!(
        under(&rt, "export-said").as_deref(),
        Some("Landing.html copied.")
    );
    press(&mut rt, "export-save");
    assert_eq!(
        saved(&rt),
        [(
            "Landing.html".to_owned(),
            "text/html".to_owned(),
            html.into_bytes()
        )]
    );
    assert_eq!(
        under(&rt, "export-said").as_deref(),
        Some("Landing.html saved.")
    );
    assert_eq!(
        rt.state.sent[1..],
        ["Copy", "Save"],
        "after the press that opened the dialog"
    );
}

#[test]
fn a_platform_that_cannot_copy_or_save_is_said_in_the_ink_of_a_failure_and_one_that_can_in_the_muted_ink()
 {
    let mut rt = opened_with(Adapters::Null);
    press(&mut rt, "export-copy");
    assert_eq!(
        under(&rt, "export-said").as_deref(),
        Some("There is no clipboard to copy to.")
    );
    assert_eq!(
        said_ink(&rt),
        bound_hex(Colour::Danger),
        "a failure reads in the danger ink"
    );
    press(&mut rt, "export-save");
    assert_eq!(
        under(&rt, "export-said").as_deref(),
        Some("There is no file dialog to save with.")
    );
    let mut rt = opened();
    press(&mut rt, "export-copy");
    assert_eq!(
        said_ink(&rt),
        bound_hex(Colour::TextMuted),
        "and success in the muted one"
    );
}

fn said_ink(rt: &LiveRt) -> String {
    let all = rt.elements();
    let said = all
        .iter()
        .position(|e| e.key.as_deref() == Some("export-said"))
        .unwrap();
    all.iter()
        .find(|e| e.parent == Some(said) && e.text.is_some())
        .unwrap()
        .text_color
        .unwrap()
        .hex()
}

fn bound_hex(role: Colour) -> String {
    meldframe_ui_rune::bound::colour(Theme::Dark, role).hex()
}
