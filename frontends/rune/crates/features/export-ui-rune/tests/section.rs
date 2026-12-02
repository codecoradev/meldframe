//! The Export section against the real app layer (E8.3.7): when it is there, what the plan says in words, the scale and Export as PNG
//! as actions the app layer answers, the button of the dialog, the keyboard order, and the properties every control has.

mod common;

use common::live::*;
use common::*;
use meldframe_app::{Action, Effect, RasterSink};
use meldframe_ui_rune::bound::{Theme, size};
use rune::Key;

fn file() -> Vec<meldframe_protocol::Node> {
    vec![frame("f1", "Landing", 600.0, 400.0), card("r1", "f1")]
}

fn ready() -> LiveRt {
    let mut rt = live(Theme::Dark, file());
    select(&mut rt, &["f1"]);
    rt
}

#[test]
fn there_is_a_section_for_one_selected_frame_and_for_nothing_else() {
    let mut rt = live(Theme::Dark, file());
    assert!(
        element(&rt, "export-section").is_none(),
        "nothing is selected"
    );
    select(&mut rt, &["r1"]);
    assert!(
        element(&rt, "export-section").is_none(),
        "a shape is selected"
    );
    select(&mut rt, &["f1", "r1"]);
    assert!(
        element(&rt, "export-section").is_none(),
        "two nodes are selected"
    );
    select(&mut rt, &["f1"]);
    assert!(element(&rt, "export-section").is_some(), "one frame");
    tell(&mut rt, Action::ClearSelection {});
    assert!(element(&rt, "export-section").is_none(), "and gone again");
}

#[test]
fn the_plan_is_the_app_layers_in_words_and_the_scale_offers_what_the_app_layer_lists() {
    let rt = ready();
    let plan = text_of(&rt, "export-plan");
    assert_eq!(plan, "Landing.png · 600 × 400 px");
    let labels: Vec<_> = ["0.5", "1", "2", "3", "4"]
        .iter()
        .map(|id| {
            element(&rt, &format!("export-scale-{id}"))
                .expect("a segment")
                .label
        })
        .collect();
    assert_eq!(
        labels,
        ["0.5x", "1x", "2x", "3x", "4x"].map(|l| Some(l.to_owned())),
        "the scales of AppLimits"
    );
}

/// The text of the first text element under the element keyed `key`.
fn text_of(rt: &LiveRt, key: &str) -> String {
    let all = rt.elements();
    let parent = all
        .iter()
        .position(|e| e.key.as_deref() == Some(key))
        .unwrap_or_else(|| panic!("no element {key}"));
    all.iter()
        .find(|e| e.parent == Some(parent) && e.text.is_some())
        .and_then(|e| e.text.clone())
        .unwrap_or_else(|| panic!("no text under {key}"))
}

#[test]
fn a_scale_is_asked_for_and_the_app_layer_answers_with_the_plan_for_it() {
    let mut rt = ready();
    press(&mut rt, "export-scale-2");
    assert_eq!(rt.state.sent, ["Png { op: SetScale { scale: 2.0 } }"]);
    assert_eq!(rt.state.app.state().export.png.scale, 2.0);
    assert_eq!(
        text_of(&rt, "export-plan"),
        "Landing@2x.png · 1200 × 800 px"
    );
    let chosen = node(&rt, "export-scale-2");
    assert!(
        chosen["states"].to_string().contains("\"checked\""),
        "{chosen}"
    );
    let before = node(&rt, "export-scale-1");
    assert!(
        !before["states"]
            .to_string()
            .replace("unchecked", "")
            .contains("checked")
    );
    press(&mut rt, "export-scale-0.5");
    assert_eq!(
        text_of(&rt, "export-plan"),
        "Landing@0.5x.png · 300 × 200 px"
    );
}

#[test]
fn export_as_png_asks_the_app_layer_and_the_effect_is_the_plan_it_made() {
    let mut rt = ready();
    press(&mut rt, "export-scale-3");
    press(&mut rt, "export-png");
    assert_eq!(
        rt.state.sent.last().map(String::as_str),
        Some("Png { op: Export { id: \"f1\", to: Download } }")
    );
    let raster: Vec<_> = rt
        .state
        .effects
        .iter()
        .filter_map(|e| match e {
            Effect::Raster {
                file,
                width,
                height,
                scale,
                to,
                ..
            } => Some((file.clone(), *width, *height, *scale, to.clone())),
            _ => None,
        })
        .collect();
    assert_eq!(
        raster,
        [(
            Some("Landing@3x.png".to_owned()),
            1800,
            1200,
            3.0,
            RasterSink::Download {}
        )],
        "what the shell is asked to draw"
    );
}

#[test]
fn a_frame_too_large_for_the_scale_says_so_with_the_scale_that_fits_and_cannot_be_exported() {
    let mut rt = live(Theme::Dark, vec![frame("big", "Wide", 1440.0, 900.0)]);
    select(&mut rt, &["big"]);
    press(&mut rt, "export-scale-4");
    assert_eq!(
        text_of(&rt, "export-plan"),
        "At 4x the image would be 5760 × 3600 px, more than the limit of 4096 × 4096 px in area. The largest scale that fits is 3x (4320 × 2700 px)."
    );
    let before = rt.state.sent.len();
    press(&mut rt, "export-png");
    assert_eq!(
        rt.state.sent.len(),
        before,
        "a disabled button sends nothing"
    );
    assert!(
        rt.state.effects.is_empty(),
        "and the app layer was asked for nothing"
    );
    assert!(
        !element(&rt, "export-png").unwrap().focusable,
        "it takes no focus"
    );
    press(&mut rt, "export-scale-3");
    assert!(element(&rt, "export-png").unwrap().focusable);
    press(&mut rt, "export-png");
    assert_eq!(rt.state.effects.len(), 1);
}

#[test]
fn a_frame_so_large_that_no_scale_fits_says_that() {
    let mut rt = live(Theme::Dark, vec![frame("huge", "Huge", 9000.0, 9000.0)]);
    select(&mut rt, &["huge"]);
    press(&mut rt, "export-scale-0.5");
    let words = text_of(&rt, "export-plan");
    assert!(
        words.starts_with("At 0.5x the image would be 4500 × 4500 px"),
        "{words}"
    );
    assert!(
        words.ends_with("No scale from 0.5x to 4x fits this frame."),
        "{words}"
    );
}

#[test]
fn the_button_of_the_dialog_asks_for_it_by_a_click_and_by_return_and_the_app_layer_opens_it() {
    let mut rt = ready();
    press(&mut rt, "export-html");
    assert_eq!(rt.state.sent, ["OpenExport"]);
    assert!(rt.state.app.state().export.dialog.is_some());
    let mut rt = ready();
    tab_to(&mut rt, "export-html");
    key(&mut rt, Key::Enter);
    assert_eq!(rt.state.sent, ["OpenExport"]);
    assert!(rt.state.app.state().export.dialog.is_some());
}

#[test]
fn tab_visits_the_chosen_scale_then_export_as_png_then_the_dialog_button_and_the_arrows_stay_in_the_scale()
 {
    let mut rt = ready();
    let mut seen = Vec::new();
    for _ in 0..4 {
        key(&mut rt, Key::Tab);
        seen.push(focused(&rt).expect("a focus"));
    }
    assert_eq!(
        seen,
        [
            "export-scale-1",
            "export-png",
            "export-html",
            "export-scale-1"
        ]
    );
    key(&mut rt, Key::Right);
    assert_eq!(
        focused(&rt).as_deref(),
        Some("export-scale-2"),
        "an arrow moves in the group"
    );
    assert_eq!(
        rt.state.app.state().export.png.scale,
        2.0,
        "and asks for the scale once"
    );
}

#[test]
fn every_control_has_a_name_a_role_and_a_hit_area_of_24_or_more() {
    let rt = ready();
    for (key, role, name) in [
        ("export-scale", "radiogroup", "PNG scale"),
        ("export-scale-2", "radio", "2x"),
        ("export-png", "button", "Export as PNG"),
        ("export-html", "button", "HTML + Tailwind…"),
    ] {
        let e = element(&rt, key).unwrap_or_else(|| panic!("no {key}"));
        assert_eq!((e.role, e.label.as_deref()), (role, Some(name)), "{key}");
        let [_, _, w, h] = e.rect;
        if key != "export-scale" {
            assert!(
                w >= size::CONTROL_SM && h >= size::CONTROL_SM,
                "{key}: {w} x {h}"
            );
        }
    }
    let heading = element(&rt, "export-heading").unwrap();
    assert_eq!(
        (heading.role, heading.text.as_deref()),
        ("heading", Some("Export"))
    );
    assert_eq!(
        node(&rt, "export-plan")["role"],
        "status",
        "the plan is a status region"
    );
}
