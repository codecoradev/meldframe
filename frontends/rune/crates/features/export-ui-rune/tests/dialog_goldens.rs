//! The element tree of the dialog for each state the web copy has, in both themes, as goldens (`tests/golden/dialog-<state>.<theme>.json`,
//! `meldframe-kit/1`: the elements with their rectangle, fill, border and ink, and the accessibility tree), byte stable across two
//! runs. A golden says where each part is, in what colour and with which names; it does not say how a focus ring, a dimmed button or the
//! scrim looks (those are pixels, and the kit's pixel test holds the dialog's own surface and scrim).

mod common;

use common::states_dialog::states;
use common::*;
use meldframe_ui_rune::bound::Theme;

#[test]
fn each_state_in_both_themes_is_its_golden_and_the_same_bytes_twice() {
    for theme in Theme::ALL {
        for (name, rt) in states(theme) {
            golden(&name, &rt);
        }
    }
    for theme in Theme::ALL {
        for (name, rt) in states(theme) {
            golden(&name, &rt);
        }
    }
}

#[test]
fn the_two_themes_differ_in_colour_and_not_in_place() {
    let (dark, light) = (
        states(Theme::Dark).remove(0).1,
        states(Theme::Light).remove(0).1,
    );
    let (a, b) = (dark.elements(), light.elements());
    assert_eq!(a.len(), b.len());
    assert!(
        a.iter()
            .zip(&b)
            .all(|(x, y)| x.key == y.key && x.rect == y.rect),
        "the same rectangles"
    );
    assert!(
        a.iter().zip(&b).any(|(x, y)| x.fill.hex() != y.fill.hex()),
        "other colours"
    );
}

#[test]
fn the_states_differ_where_the_app_layer_or_the_view_does() {
    let all = states(Theme::Dark);
    let get = |n: &str| {
        &all.iter()
            .find(|(name, _)| name.starts_with(&format!("dialog-{n}.")))
            .expect(n)
            .1
    };
    let has = |n: &str, key: &str| element(get(n), key).is_some();
    // The report, the review note and the file chooser come and go with what the app layer says.
    assert!(has("html-tailwind", "export-unsupported") && has("html-tailwind", "export-warnings"));
    assert!(
        !has("no-review-no-report", "export-unsupported")
            && !has("no-review-no-report", "export-review")
    );
    assert!(has("review-count", "export-review") && has("html-tailwind", "export-review"));
    assert!(has("html-tailwind", "export-file") && !has("html-plain-css", "export-file"));
    assert!(has("html-too-large", "export-error") && !has("html-too-large", "export-code"));
    assert!(has("png-ready", "export-dialog-png") && !has("png-ready", "export-code"));
    // The stylesheet is what the preview shows in its state.
    assert_eq!(
        element(get("html-stylesheet"), "export-code")
            .unwrap()
            .label
            .as_deref(),
        Some("meldframe.css preview")
    );
    assert_eq!(
        element(get("html-tailwind"), "export-code")
            .unwrap()
            .label
            .as_deref(),
        Some("Landing.html preview")
    );
    // A line that was said, and a button that cannot be pressed.
    assert!(!has("html-tailwind", "export-said-text"));
    assert!(
        !element(get("html-too-large"), "export-copy")
            .unwrap()
            .focusable
    );
    assert!(
        !element(get("png-too-large"), "export-dialog-png")
            .unwrap()
            .focusable
    );
    assert!(
        !element(get("png-no-scale-fits"), "export-dialog-png")
            .unwrap()
            .focusable
    );
    assert!(
        element(get("png-scale-2x"), "export-dialog-png")
            .unwrap()
            .focusable
    );
    // Twelve different windows.
    let mut trees: Vec<_> = all
        .iter()
        .map(|(_, rt)| rt.accessibility_json().to_string())
        .collect();
    trees.sort();
    trees.dedup();
    assert_eq!(trees.len(), all.len());
}
