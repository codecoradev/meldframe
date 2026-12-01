//! The hostile names scenario of `hostile-names-e2e.mjs` for the Export dialog (U9): a frame and a text whose names hold U+202E and
//! U+200B. The names are made safe where they enter the app layer (`label` for the name, `file_stem` for the file name), so what the
//! dialog draws outside the preview is what the app layer gave, and the files are saved under clean names. The preview shows the
//! exported file, which carries the node names as written (`data-name`, `title`): file content, as the script treats it, so it is the
//! one place a hidden character is, and this pins that it is only there.

mod common;

use common::live::*;
use common::*;
use meldframe_app::Effect;
use meldframe_ui_rune::bound::Theme;
use serde_json::{Value, json};

const HIDDEN: [char; 6] = [
    '\u{202e}', '\u{200b}', '\u{2800}', '\u{feff}', '\u{3164}', '\u{2066}',
];

fn opened() -> LiveRt {
    let mut rt = live_dialog(
        Theme::Dark,
        vec![
            frame("f1", "Hero\u{202e}\u{200b} Frame", 600.0, 400.0),
            text_node("t1", "f1", "Title\u{202e}\u{200b} Text"),
        ],
    );
    select(&mut rt, &["f1"]);
    press(&mut rt, "export-html");
    rt
}

/// The indices of the elements that are the preview or are inside it.
fn in_preview(rt: &LiveRt) -> Vec<bool> {
    let all = rt.elements();
    let mut flags = vec![false; all.len()];
    for (i, e) in all.iter().enumerate() {
        flags[i] = e.key.as_deref() == Some("export-code") || e.parent.is_some_and(|p| flags[p]);
    }
    flags
}

/// Every text, label and description outside the preview.
fn chrome_words(rt: &LiveRt) -> Vec<String> {
    let flags = in_preview(rt);
    let mut out = Vec::new();
    for (i, e) in rt.elements().into_iter().enumerate() {
        if !flags[i] {
            out.extend([e.text, e.label, e.description].into_iter().flatten());
        }
    }
    out
}

/// Every name and description of the accessibility tree outside the preview.
fn chrome_tree_words(v: &Value, out: &mut Vec<String>) {
    if v["key"] == "export-code" {
        return;
    }
    for field in ["name", "description"] {
        out.extend(v[field].as_str().map(String::from));
    }
    for c in v["children"].as_array().into_iter().flatten() {
        chrome_tree_words(c, out);
    }
}

#[test]
fn the_title_the_description_the_report_and_every_label_of_the_dialog_carry_clean_names() {
    let rt = opened();
    let d = element(&rt, "export-dialog").unwrap();
    assert_eq!(d.label.as_deref(), Some("Export Hero Frame"));
    assert!(
        d.description
            .as_deref()
            .unwrap()
            .contains("the frame Hero Frame as HTML")
    );
    let rows = chrome_words(&rt);
    assert!(
        rows.iter().any(|w| w == "Title Text"),
        "the report names the node cleanly: {rows:?}"
    );
    for w in &rows {
        assert!(!w.contains(HIDDEN), "a hidden character in {w:?}");
    }
    let mut tree = Vec::new();
    chrome_tree_words(&rt.accessibility_json(), &mut tree);
    assert!(tree.len() > 20, "the tree was read: {}", tree.len());
    for w in &tree {
        assert!(
            !w.contains(HIDDEN),
            "a hidden character in the accessibility tree: {w:?}"
        );
    }
    assert_eq!(
        element(&rt, "export-code").unwrap().label.as_deref(),
        Some("Hero Frame.html preview")
    );
}

#[test]
fn the_files_are_saved_under_clean_names_the_html_the_stylesheet_and_the_png() {
    let mut rt = opened();
    press(&mut rt, "export-save");
    press(&mut rt, "export-file-css");
    press(&mut rt, "export-save");
    let names: Vec<String> = saved(&rt).into_iter().map(|f| f.0).collect();
    assert_eq!(names, ["Hero Frame.html", "meldframe.css"]);
    assert_eq!(
        text(&rt, "export-said-text")
            .or_else(|| said(&rt))
            .as_deref(),
        Some("meldframe.css saved.")
    );
    press(&mut rt, "tab-png");
    press(&mut rt, "export-dialog-png");
    let files: Vec<_> = rt
        .state
        .effects
        .iter()
        .filter_map(|e| {
            if let Effect::Raster { file, .. } = e {
                file.clone()
            } else {
                None
            }
        })
        .collect();
    assert_eq!(files, ["Hero Frame.png"]);
}

fn said(rt: &LiveRt) -> Option<String> {
    let all = rt.elements();
    let said = all
        .iter()
        .position(|e| e.key.as_deref() == Some("export-said"))?;
    all.iter()
        .find(|e| e.parent == Some(said) && e.text.is_some())
        .and_then(|e| e.text.clone())
}

#[test]
fn the_names_as_written_are_in_the_preview_of_the_file_and_only_there() {
    let mut rt = opened();
    let html = rt.state.app.state().export.dialog.clone().unwrap().html;
    assert!(
        html.contains('\u{202e}'),
        "the exported file carries the name as written"
    );
    let lines = {
        let flags = in_preview(&rt);
        rt.elements()
            .into_iter()
            .enumerate()
            .filter(|(i, _)| flags[*i])
            .filter_map(|(_, e)| e.text)
            .collect::<Vec<_>>()
    };
    assert!(
        lines.iter().any(|l| l.contains('\u{202e}')),
        "so does the preview, which draws the file as it is"
    );
    // A name changed to a clean one by an agent leaves none of them anywhere.
    remote_update(&mut rt, "agent:claude", "f1", json!({"name": "Clean"}));
    remote_update(&mut rt, "agent:claude", "t1", json!({"name": "Clean text"}));
    for w in all_text(&rt) {
        assert!(!w.contains(HIDDEN), "a hidden character in {w:?}");
    }
}
