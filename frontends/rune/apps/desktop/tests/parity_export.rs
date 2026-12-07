//! The Export section and dialog through the editor root's window (E8.3.12, the Rune counterpart of
//! `packages/web-export/scripts/export-e2e.mjs`): the scales and the plan in words for each, what Export as PNG asks of the transport
//! for each scale (the file name and the size), the area limit with the largest scale that fits, the dialog's name and description, its
//! HTML preview and the report of what is left out, the style and the file it shows, the PNG tab, a dialog opened again, a change of
//! an agent in the open dialog, the focus kept inside it, and a frame whose name holds hidden characters (rule U9) named clean in the
//! section, the dialog and the file. What `design_export.rs` already asks (where the section stands, the three ways to close, Copy and
//! Save through the null adapters, Review, the keys behind the dialog, the goldens) is not repeated. Headless on Linux, the real app
//! layer; no macOS window.
//!
//! What cannot be asked here, and is not covered: the pixels of a saved PNG and its pixel size (nothing draws or saves the image: the
//! shell hands the transport an `Effect::Raster` and no host answers it, `design_export.rs` pins that, so what is asserted is the size
//! the app layer asked for), the clipboard text and the downloaded HTML (the null adapters say they cannot), the File menu (the editor
//! root has none: `parity_palette.rs` pins it) and the page behind the dialog not scrolling. The React chunk check has no Rune twin.

use meldframe_app::Effect;
use meldframe_desktop::editor::Root;
use meldframe_desktop::headless;
use meldframe_protocol::{Node, NodePatch};
use rune::Key;

#[allow(dead_code)]
mod common;
use common::design::*;

const RLO: char = '\u{202e}';
const ZWSP: char = '\u{200b}';

/// A frame of 600 by 400 with a rectangle and a text with a shadow (a shadow of a text is left out of the HTML, which the report says).
fn landing(name: &str) -> Vec<Node> {
    serde_json::from_value(serde_json::json!([
        {"id": "f", "type": "frame", "name": name, "x": 0, "y": 0, "w": 600, "h": 400, "fill": "#e6ece8"},
        {"id": "r", "type": "rect", "name": "Card x", "parentId": "f", "x": 20, "y": 80, "w": 200, "h": 120, "fill": "#9aa8a0"},
        {"id": "t", "type": "text", "name": "Hero Title x", "parentId": "f", "x": 20, "y": 20, "w": 300, "h": 40,
         "text": "Design with your agent", "fontSize": 24,
         "shadows": [{"x": 0, "y": 2, "blur": 4, "spread": 0, "color": "#00000040"}]}
    ]))
    .expect("the nodes parse")
}

/// The editor root, tall enough for the Export section, over [`landing`] with the frame selected.
fn opened_named(name: &str) -> Rt {
    let name = name.to_owned();
    let mut rt = headless::runtime_of(Root::Editor, TALL, move || {
        state_of(landing(&name), vec!["f".to_owned()])
    });
    settle(&mut rt);
    rt
}

fn opened() -> Rt {
    opened_named("Landing x")
}

/// The words of a status line (the text is in a child of the region, which has none of its own).
fn words(rt: &Rt, key: &str) -> String {
    text_under(rt, key).unwrap_or_default()
}

/// The labels of the radios of a group, in order.
fn labels(rt: &Rt, group: &str) -> Vec<String> {
    let mut all: Vec<_> = rt
        .elements()
        .into_iter()
        .filter(|e| {
            e.key
                .as_deref()
                .is_some_and(|k| k.starts_with(&format!("{group}-")))
                && e.role == "radio"
        })
        .collect();
    all.sort_by(|a, b| a.rect[0].total_cmp(&b.rect[0]));
    all.into_iter().filter_map(|e| e.label).collect()
}

/// The texts of the elements below the one keyed `key`.
fn texts_under(rt: &Rt, key: &str) -> Vec<String> {
    let root = must(rt, key).path;
    rt.elements()
        .into_iter()
        .filter(|e| e.path.starts_with(&format!("{root}/")))
        .filter_map(|e| e.text)
        .collect()
}

/// The `Effect::Raster` the last press asked, as its scale, size, file and sink.
fn raster(rt: &Rt) -> Option<(f64, u32, u32, Option<String>, String)> {
    rt.state.outbox().iter().rev().find_map(|e| match e {
        Effect::Raster {
            scale,
            width,
            height,
            file,
            to,
            ..
        } => Some((*scale, *width, *height, file.clone(), format!("{to:?}"))),
        _ => None,
    })
}

fn enabled(rt: &Rt, key: &str) -> bool {
    fn find(n: &serde_json::Value, key: &str) -> Option<serde_json::Value> {
        if n["key"] == key {
            return Some(n.clone());
        }
        n["children"].as_array()?.iter().find_map(|c| find(c, key))
    }
    !find(&rt.accessibility_json(), key)
        .unwrap_or_else(|| panic!("no accessibility node keyed {key}"))["states"]
        .as_array()
        .is_some_and(|s| s.iter().any(|v| v == "disabled"))
}

fn resize_frame(rt: &mut Rt, seq: u64, w: f64, h: f64) {
    let command = patch(
        "f",
        NodePatch {
            w: Some(w),
            h: Some(h),
            ..NodePatch::default()
        },
    );
    act(rt, vec![from_another_actor(seq, command)]);
}

#[test]
fn the_section_offers_five_scales_and_words_the_plan_for_each_and_asks_the_transport_for_that_size()
{
    let mut rt = opened();
    assert_eq!(
        labels(&rt, "export-scale"),
        ["0.5x", "1x", "2x", "3x", "4x"],
        "the scales offered"
    );
    assert_eq!(words(&rt, "export-plan"), "Landing x.png · 600 × 400 px");
    for (scale, key, plan, size) in [
        ("2x", "export-scale-2", "Landing x@2x.png", (1200, 800)),
        ("0.5x", "export-scale-0.5", "Landing x@0.5x.png", (300, 200)),
        ("3x", "export-scale-3", "Landing x@3x.png", (1800, 1200)),
        ("4x", "export-scale-4", "Landing x@4x.png", (2400, 1600)),
    ] {
        click(&mut rt, key);
        assert_eq!(
            words(&rt, "export-plan"),
            format!("{plan} · {} × {} px", size.0, size.1),
            "{scale}"
        );
        click(&mut rt, "export-png");
        let (s, w, h, file, to) = raster(&rt).unwrap_or_else(|| panic!("{scale}: no raster"));
        assert_eq!((w, h), size, "{scale}: the size asked");
        assert_eq!(file.as_deref(), Some(plan), "{scale}: the file's name");
        assert!(
            to.starts_with("Download"),
            "{scale}: the sink is a file, not the clipboard: {to}"
        );
        assert!((s - scale.trim_end_matches('x').parse::<f64>().unwrap()).abs() < 1e-9);
        // The press made the request; nothing draws it (design_export.rs), so the section is still there for the next scale.
        assert!(element(&rt, "export-section").is_some());
    }
}

#[test]
fn a_scale_over_the_area_limit_is_refused_before_anything_is_asked_with_the_largest_that_fits() {
    let mut rt = opened();
    click(&mut rt, "export-scale-4");
    resize_frame(&mut rt, 1, 1440.0, 900.0);
    assert_eq!(
        words(&rt, "export-plan"),
        "At 4x the image would be 5760 × 3600 px, more than the limit of 4096 × 4096 px in area. \
         The largest scale that fits is 3x (4320 × 2700 px)."
    );
    assert!(!enabled(&rt, "export-png"), "Export as PNG is off");
    let asked = rt.state.outbox().len();
    click(&mut rt, "export-png");
    assert_eq!(rt.state.outbox().len(), asked, "a press on it asks nothing");
    click(&mut rt, "export-scale-3");
    assert!(enabled(&rt, "export-png"));
    click(&mut rt, "export-png");
    let (_, w, h, file, _) = raster(&rt).expect("a raster");
    assert_eq!((w, h), (4320, 2700));
    assert_eq!(file.as_deref(), Some("Landing x@3x.png"));
    resize_frame(&mut rt, 2, 600.0, 400.0);
    assert_eq!(
        words(&rt, "export-plan"),
        "Landing x@3x.png · 1800 × 1200 px"
    );
}

#[test]
fn the_dialog_is_named_for_the_frame_shows_the_html_and_says_what_it_left_out() {
    let mut rt = opened();
    click(&mut rt, "export-html");
    let tree = rt.accessibility_json().to_string();
    assert!(
        tree.contains("\"name\":\"Export Landing x\""),
        "the title names the dialog"
    );
    assert!(
        tree.contains("Your file is not changed."),
        "and the description says the file is not changed"
    );
    let code = texts_under(&rt, "export-code").join("\n");
    assert!(
        code.contains("<!doctype html>"),
        "the preview is the document"
    );
    assert!(
        must(&rt, "export-code")
            .label
            .as_deref()
            .is_some_and(|l| l.ends_with("preview")),
        "the preview is a region named for its file"
    );
    let left_out = texts_under(&rt, "export-unsupported").join("\n");
    assert!(
        left_out.contains("Hero Title x") && left_out.contains("on_text"),
        "the report names the text and the property: {left_out}"
    );
    assert_eq!(
        focused(&rt).as_deref(),
        Some("tab-html"),
        "the first focus is the selected tab"
    );
}

#[test]
fn plain_css_has_its_styles_inline_and_tailwind_has_the_stylesheet_the_html_links() {
    let mut rt = opened();
    click(&mut rt, "export-html");
    assert_eq!(labels(&rt, "export-file")[0], "HTML");
    assert_eq!(
        labels(&rt, "export-file")[1],
        "meldframe.css",
        "the second file"
    );
    click(&mut rt, "export-file-css");
    assert_eq!(
        must(&rt, "export-code").label.as_deref(),
        Some("meldframe.css preview"),
        "the stylesheet is shown"
    );
    click(&mut rt, "export-style-css");
    assert!(
        element(&rt, "export-file").is_none(),
        "plain CSS has no second file"
    );
    let code = texts_under(&rt, "export-code").join("\n");
    assert!(
        code.contains("<style"),
        "the styles are in the document: {code}"
    );
}

#[test]
fn the_png_tab_shows_the_scales_and_the_size_and_asks_for_the_file() {
    let mut rt = opened();
    click(&mut rt, "export-html");
    click(&mut rt, "tab-png");
    assert_eq!(
        labels(&rt, "export-dialog-scale"),
        ["0.5x", "1x", "2x", "3x", "4x"]
    );
    click(&mut rt, "export-dialog-scale-1");
    assert!(words(&rt, "export-dialog-plan").contains("600 × 400 px"));
    click(&mut rt, "export-dialog-png");
    let (_, w, h, file, to) = raster(&rt).expect("a raster");
    assert_eq!((w, h), (600, 400));
    assert_eq!(file.as_deref(), Some("Landing x.png"));
    assert!(to.starts_with("Download"));
}

#[test]
fn a_dialog_opened_again_starts_on_the_html_tab_and_says_nothing_from_the_last_one() {
    let mut rt = opened();
    click(&mut rt, "export-html");
    click(&mut rt, "export-copy");
    assert!(
        text_under(&rt, "export-said").is_some(),
        "the copy said that it could not"
    );
    click(&mut rt, "tab-png");
    press(&mut rt, Key::Escape);
    assert!(element(&rt, "export-dialog").is_none());
    click(&mut rt, "export-html");
    assert!(element(&rt, "export-html-tab").is_some() && element(&rt, "export-png-tab").is_none());
    assert_eq!(
        text_under(&rt, "export-said"),
        None,
        "no line from the last dialog"
    );
}

#[test]
fn a_change_by_an_agent_shows_in_the_open_dialog_and_in_its_title() {
    let mut rt = opened();
    click(&mut rt, "export-html");
    let fill = patch(
        "f",
        NodePatch {
            fill: Some("#12ab34".into()),
            ..NodePatch::default()
        },
    );
    act(&mut rt, vec![from_another_actor(1, fill)]);
    assert!(
        texts_under(&rt, "export-code")
            .join("\n")
            .to_lowercase()
            .contains("12ab34"),
        "the new fill is in the preview"
    );
    let name = patch(
        "f",
        NodePatch {
            name: Some("Landing x again".into()),
            ..NodePatch::default()
        },
    );
    act(&mut rt, vec![from_another_actor(2, name)]);
    assert!(
        rt.accessibility_json()
            .to_string()
            .contains("\"name\":\"Export Landing x again\""),
        "the title follows the name"
    );
    press(&mut rt, Key::Escape);
    assert!(element(&rt, "export-dialog").is_none(), "Escape closes it");
}

#[test]
fn tab_and_shift_tab_keep_the_focus_inside_the_dialog_also_when_pressed_fast() {
    let mut rt = opened();
    click(&mut rt, "export-html");
    let dialog = must(&rt, "export-dialog");
    for shift in [false, true] {
        for n in [7, 8, 9, 20] {
            for _ in 0..n {
                if shift {
                    rt.key(rune::KeyEvent {
                        key: Key::Tab,
                        mods: rune::Mods {
                            shift: true,
                            ..rune::Mods::default()
                        },
                    });
                } else {
                    rt.key(rune::KeyEvent::from(Key::Tab));
                }
            }
            settle(&mut rt);
            let on = rt
                .elements()
                .into_iter()
                .find(|e| e.focused)
                .expect("a focus");
            assert!(
                inside(&on, &dialog),
                "shift {shift} x{n}: the focus left the dialog for {:?}",
                on.key
            );
        }
    }
}

/// A frame whose name holds a right-to-left override and a zero width space: the section, the title and the name of the file say
/// `Hero x`. The preview carries the node names as written (it draws the exported file, as the web copy does), so it is left out of
/// the scan, as the web script leaves its code preview out.
#[test]
fn a_hostile_frame_name_is_clean_in_the_section_the_dialog_and_the_file_name() {
    let mut rt = opened_named(&format!("He{RLO}ro x{ZWSP}"));
    assert_eq!(words(&rt, "export-plan"), "Hero x.png · 600 × 400 px");
    click(&mut rt, "export-png");
    assert_eq!(raster(&rt).and_then(|r| r.3).as_deref(), Some("Hero x.png"));
    click(&mut rt, "export-html");
    assert!(
        rt.accessibility_json()
            .to_string()
            .contains("\"name\":\"Export Hero x\""),
        "the dialog's title"
    );
    click(&mut rt, "tab-png");
    click(&mut rt, "export-dialog-png");
    assert_eq!(raster(&rt).and_then(|r| r.3).as_deref(), Some("Hero x.png"));
    // Back to the HTML tab, where the preview is (the press leaves the dialog open on its tab).
    click(&mut rt, "tab-html");
    let code = must(&rt, "export-code").path;
    for e in rt.elements() {
        if e.path.starts_with(&format!("{code}/")) || e.path == code {
            continue;
        }
        for s in [&e.text, &e.label, &e.description].into_iter().flatten() {
            assert_eq!(
                meldframe_text::first_hidden(s, true),
                None,
                "{s:?} of {:?} holds a hidden character",
                e.key
            );
        }
    }
}
