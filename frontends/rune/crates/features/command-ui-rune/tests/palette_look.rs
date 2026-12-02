//! What the command palette lists and how it is drawn (E8.3.10), headless: the entries and their order are the app layer's, for either
//! platform; typing narrows the list as the app layer finds; the card is a dialog with a named field and list; a long label does not
//! run over the card; and the tree is a golden for each theme and platform. How the card is painted is read in `tests/pixels.rs`.

#[allow(dead_code)]
mod common;
use common::*;
use meldframe_app::PaletteRun;
use meldframe_app::palette::Entry;
use meldframe_ui_rune::bound::Theme;
use meldframe_ui_rune::gallery::dump_of;
use serde_json::json;

#[test]
fn it_lists_the_entries_of_the_app_layer_in_its_order_with_their_groups_and_shortcuts_for_each_platform()
 {
    for mac in [false, true] {
        let rt = opened(mac);
        let want = rt.state.app.palette("", mac);
        assert!(
            want.len() >= 20,
            "the app layer lists {} entries",
            want.len()
        );
        let ids: Vec<String> = want.iter().map(|e| e.id.clone()).collect();
        assert_eq!(listed(&rt), ids, "same entries, same order (mac={mac})");
        let shown = texts(&rt);
        for e in &want {
            assert!(shown.contains(&e.label), "label {}", e.label);
            if let Some(key) = &e.shortcut {
                assert!(shown.contains(key), "shortcut {key} of {}", e.label);
            }
        }
    }
    let on = |mac| texts(&opened(mac)).join("|");
    assert!(on(true).contains('\u{2318}') && !on(true).contains("Ctrl+Z"));
    assert!(on(false).contains("Ctrl+Z") && !on(false).contains('\u{2318}'));
}

#[test]
fn the_focus_goes_into_the_search_field_and_the_first_row_that_can_run_is_highlighted() {
    let rt = opened(false);
    assert_eq!(
        focused(&rt).as_deref(),
        Some("input"),
        "the field has the focus"
    );
    let all = rt.state.app.palette("", false);
    let first = all.iter().find(|e| e.enabled).unwrap();
    assert_eq!(highlighted(&rt).as_deref(), Some(first.id.as_str()));
}

#[test]
fn the_palette_is_a_dialog_with_a_named_search_field_and_a_named_list() {
    let rt = opened(false);
    let tree = rt.accessibility_json().to_string();
    for name in ["Command palette", "Search commands", "Commands"] {
        assert!(
            tree.contains(&format!("\"name\":\"{name}\"")),
            "{name}: {tree}"
        );
    }
}

#[test]
fn typing_is_text_for_the_field_and_narrows_the_list_to_what_the_app_layer_finds() {
    let mut rt = opened(false);
    type_text(&mut rt, "frame");
    assert_eq!(rt.state.query.text, "frame");
    let want = rt.state.app.palette("frame", false);
    assert!(!want.is_empty() && want.len() < rt.state.app.palette("", false).len());
    let ids: Vec<String> = want.iter().map(|e| e.id.clone()).collect();
    assert_eq!(listed(&rt), ids);
    assert!(
        rt.state.log.is_empty(),
        "no key of the text went to the window: {:?}",
        rt.state.log
    );
    let best = want.iter().find(|e| e.enabled).unwrap();
    assert_eq!(highlighted(&rt).as_deref(), Some(best.id.as_str()));
    assert!(texts(&rt).contains(&format!("{} results", want.len())));
}

fn hostile() -> Vec<Entry> {
    let long = "An entry whose label is a good deal longer than the card is wide and goes on and on and on and on and on and on";
    (0..3)
        .map(|i| Entry {
            id: format!("long-{i}"),
            label: long.to_owned(),
            group: "A group",
            shortcut: Some("Ctrl+Shift+Alt+Z".to_owned()),
            detail: Some("1440 \u{d7} 900 and then a great many more words that make it as long as a sentence can be".repeat(3)),
            enabled: true,
            keywords: &[],
            opens_dialog: false,
            run: PaletteRun::Undo,
        })
        .collect()
}

#[test]
fn a_long_label_is_cut_inside_the_card_and_the_shortcut_stays_in_view() {
    let rt = page_with(Theme::Dark, false, true, Some(hostile()));
    let card = rect_of(&rt, "palette");
    let right = card[0] + card[2];
    for e in rt.elements() {
        if e.path.contains("/palette/") && e.rect[2] > 0.0 {
            assert!(
                e.rect[0] + e.rect[2] <= right + 0.01,
                "{:?} runs over the card: {:?}",
                e.key,
                e.rect
            );
        }
    }
    assert!(texts(&rt).contains(&"Ctrl+Shift+Alt+Z".to_owned()));
    let labels: Vec<_> = rt
        .elements()
        .into_iter()
        .filter(|e| e.text.as_deref().is_some_and(|t| t.starts_with("An entry")))
        .collect();
    assert_eq!(labels.len(), 3);
    for label in labels {
        assert!(label.text_cut, "the label is cut at the shortcut");
        assert!(
            label.rect[2] >= 120.0,
            "a long detail leaves the label room: {:?}",
            label.rect
        );
    }
}

#[test]
fn the_palette_is_a_golden_for_each_theme_and_platform_and_for_a_query_and_no_result() {
    let mut all = serde_json::Map::new();
    for theme in Theme::ALL {
        for mac in [false, true] {
            for query in ["", "zoom", "xyzzy"] {
                let make = || {
                    let mut rt = page(theme, mac, true);
                    type_text(&mut rt, query);
                    rt
                };
                let (a, b) = (dump_of(&make()), dump_of(&make()));
                assert!(a == b, "two runs give the same dump");
                all.insert(
                    format!(
                        "{}-{}-{}",
                        theme.name(),
                        if mac { "mac" } else { "other" },
                        if query.is_empty() { "all" } else { query }
                    ),
                    a,
                );
            }
        }
    }
    golden("palette.json", &json!({ "palette": all }));
}
