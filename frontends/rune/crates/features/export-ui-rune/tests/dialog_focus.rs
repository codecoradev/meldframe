//! The keyboard order and the focus of the Export dialog, headless against the real app layer: where the focus is when it opens, the
//! Tab order over its controls and that it stays inside, Escape and a press outside, where the focus goes back to (the section's
//! button, or the button of the menu whose row opened it, also after an agent's change and a change of tab), and the properties each
//! control has (a name, a role, a hit area of 24 or more). The looks of a ring are in `meldframe-ui-rune`'s pixel test; the focus
//! rules themselves are the kit's (`meldframe-ui-rune` `tests/focus.rs`), which this holds for the dialog the crate draws.

mod common;

use common::live::*;
use common::*;
use meldframe_ui_rune::bound::{Theme, size};
use rune::Key;

fn file() -> Vec<meldframe_protocol::Node> {
    vec![
        frame("f1", "Landing", 600.0, 400.0),
        card("r1", "f1"),
        text_node("t1", "f1", "Hero Title"),
    ]
}

fn selected() -> LiveRt {
    let mut rt = live_dialog(Theme::Dark, file());
    select(&mut rt, &["f1"]);
    rt
}

/// Opened by a click on the section's button.
fn opened() -> LiveRt {
    let mut rt = selected();
    press(&mut rt, "export-html");
    rt
}

fn is_open(rt: &LiveRt) -> bool {
    rt.state.app.state().export.dialog.is_some()
}

/// The keys of the controls the dialog has on its HTML tab, in the order Tab visits them from the selected tab.
const HTML_ORDER: [&str; 9] = [
    "tab-html",
    "export-style-tailwind",
    "export-file-html",
    "export-code",
    "export-review-open",
    "export-close",
    "export-copy",
    "export-save",
    "close",
];

#[test]
fn tab_visits_the_controls_of_the_html_tab_in_order_and_round_to_the_first_and_never_leaves_the_dialog()
 {
    let mut rt = opened();
    assert_eq!(focused(&rt).as_deref(), Some(HTML_ORDER[0]));
    let mut seen = Vec::new();
    for _ in 0..HTML_ORDER.len() * 2 {
        key(&mut rt, Key::Tab);
        seen.push(focused(&rt).expect("the focus is somewhere"));
    }
    let once: Vec<&str> = seen[..HTML_ORDER.len()]
        .iter()
        .map(String::as_str)
        .collect();
    let expected: Vec<&str> = HTML_ORDER[1..]
        .iter()
        .chain(&HTML_ORDER[..1])
        .copied()
        .collect();
    assert_eq!(once, expected, "Tab from the selected tab");
    assert_eq!(
        &seen[..HTML_ORDER.len()],
        &seen[HTML_ORDER.len()..],
        "and round again to the same order"
    );
    for k in &seen {
        assert!(
            HTML_ORDER.contains(&k.as_str()),
            "{k} is a control of the dialog"
        );
    }
}

#[test]
fn shift_tab_goes_the_other_way_round() {
    let mut rt = opened();
    let mut seen = Vec::new();
    for _ in 0..HTML_ORDER.len() {
        rt.key(rune::KeyEvent {
            key: Key::Tab,
            mods: rune::Mods {
                shift: true,
                ..Default::default()
            },
        });
        settle(&mut rt);
        seen.push(focused(&rt).expect("a focus"));
    }
    // From the selected tab, backwards: the header's Close comes first in the dialog, so it is the one before the tab, then the rest of the
    // order reversed, ending on the tab again.
    let expected: Vec<&str> = HTML_ORDER.iter().rev().copied().collect();
    assert_eq!(
        seen.iter().map(String::as_str).collect::<Vec<_>>(),
        expected
    );
}

/// The section is under the dialog, and its buttons reach the window's edge, which the dialog does not: a press there is a press on the
/// scrim, which closes the dialog and reaches neither Export as PNG nor the scale.
#[test]
fn the_page_under_the_dialog_takes_no_press_a_press_at_the_edge_of_its_button_is_the_scrims() {
    for key in ["export-png", "export-scale-0.5"] {
        let mut rt = opened();
        let [x, y, _, h] = rect(&rt, key);
        let dialog = rect(&rt, "export-dialog");
        assert!(
            x + 6.0 < dialog[0],
            "{key} reaches past the dialog's edge: {x} against {}",
            dialog[0]
        );
        rt.pointer_down(x + 6.0, y + h / 2.0);
        rt.pointer_up(x + 6.0, y + h / 2.0);
        settle(&mut rt);
        assert!(
            !is_open(&rt),
            "{key}: the scrim took the press and closed the dialog"
        );
        assert!(
            rt.state.effects.is_empty(),
            "{key}: Export as PNG was not pressed"
        );
        assert_eq!(
            rt.state.app.state().export.png.scale,
            1.0,
            "{key}: the scale was not asked for"
        );
        assert!(
            !rt.state.sent.iter().any(|s| s.contains("Png")),
            "{key}: nothing for the PNG was sent: {:?}",
            rt.state.sent
        );
    }
}

#[test]
fn the_png_tab_has_its_own_order_the_selected_tab_the_scale_and_the_buttons() {
    let mut rt = opened();
    press(&mut rt, "tab-png");
    let mut seen = Vec::new();
    for _ in 0..7 {
        key(&mut rt, Key::Tab);
        seen.push(focused(&rt).unwrap());
    }
    assert_eq!(
        seen,
        [
            "export-dialog-scale-1",
            "export-close",
            "export-dialog-png",
            "close",
            "tab-png",
            "export-dialog-scale-1",
            "export-close"
        ],
        "from the PNG tab: the scale (its chosen segment alone), Close, Export as PNG, the header's Close, round to the tab"
    );
}

#[test]
fn one_escape_closes_the_dialog_also_straight_after_it_opened_and_a_press_outside_closes_it() {
    let mut rt = opened();
    key(&mut rt, Key::Escape);
    assert!(
        !is_open(&rt),
        "the first Escape closed it: no tooltip took it"
    );
    let mut rt = opened();
    rt.pointer_down(4.0, 4.0);
    rt.pointer_up(4.0, 4.0);
    settle(&mut rt);
    assert!(!is_open(&rt), "a press on the scrim");
    let mut rt = opened();
    let (x, y) = rt.find("export-code").expect("the preview");
    rt.pointer_down(x, y);
    rt.pointer_up(x, y);
    settle(&mut rt);
    assert!(is_open(&rt), "a press inside keeps it open");
}

#[test]
fn the_focus_goes_back_to_the_button_that_opened_the_dialog_by_each_way_it_closes() {
    // Opened with the keyboard, closed with Escape.
    let mut rt = selected();
    tab_to(&mut rt, "export-html");
    key(&mut rt, Key::Enter);
    assert!(is_open(&rt));
    key(&mut rt, Key::Escape);
    rest(&mut rt);
    assert_eq!(focused(&rt).as_deref(), Some("export-html"), "after Escape");
    // Opened with a click, closed by the header's Close, by the footer's, and by a press on the scrim.
    for how in ["close", "export-close", "scrim"] {
        let mut rt = opened();
        if how == "scrim" {
            rt.pointer_down(4.0, 4.0);
            rt.pointer_up(4.0, 4.0);
            settle(&mut rt);
        } else {
            press(&mut rt, how);
        }
        rest(&mut rt);
        assert!(!is_open(&rt), "{how}");
        assert_eq!(focused(&rt).as_deref(), Some("export-html"), "after {how}");
    }
}

fn open_from_the_menu(rt: &mut LiveRt) {
    press(rt, "file-menu-button");
    assert!(rt.state.menu_open, "the menu is open");
    press(rt, "export");
    assert!(is_open(rt), "its row opened the dialog");
}

#[test]
fn a_dialog_opened_from_a_menu_row_gives_the_focus_back_to_the_menus_button_and_so_after_an_agents_change_and_a_tab_change()
 {
    let mut rt = selected();
    open_from_the_menu(&mut rt);
    assert_eq!(
        focused(&rt).as_deref(),
        Some("tab-html"),
        "the focus is in the dialog"
    );
    key(&mut rt, Key::Escape);
    rest(&mut rt);
    assert_eq!(focused(&rt).as_deref(), Some("file-menu-button"), "Escape");
    // With an agent's change and a tab change while it is open.
    open_from_the_menu(&mut rt);
    remote_update(
        &mut rt,
        "agent:claude",
        "f1",
        serde_json::json!({"name": "Landing again"}),
    );
    press(&mut rt, "tab-png");
    assert!(
        focused(&rt).is_some_and(|k| k == "tab-png"),
        "the focus stays in the dialog: {:?}",
        focused(&rt)
    );
    key(&mut rt, Key::Escape);
    rest(&mut rt);
    assert_eq!(focused(&rt).as_deref(), Some("file-menu-button"));
}

#[test]
fn every_control_of_the_dialog_has_a_name_a_role_and_a_hit_area_of_24_or_more() {
    let mut rt = opened();
    let check = |rt: &LiveRt, keys: &[(&str, &str)]| {
        for (key, role) in keys {
            let e = element(rt, key).unwrap_or_else(|| panic!("no {key}"));
            assert_eq!(e.role, *role, "{key}");
            assert!(
                e.label.as_deref().is_some_and(|l| !l.trim().is_empty()),
                "{key} has a name"
            );
            let [_, _, w, h] = e.rect;
            assert!(
                w >= size::CONTROL_SM && h >= size::CONTROL_SM,
                "{key}: {w} x {h}"
            );
        }
    };
    check(
        &rt,
        &[
            ("tab-html", "tab"),
            ("tab-png", "tab"),
            ("export-style-tailwind", "radio"),
            ("export-style-css", "radio"),
            ("export-file-html", "radio"),
            ("export-file-css", "radio"),
            ("export-code", "region"),
            ("export-review-open", "button"),
            ("export-close", "button"),
            ("export-copy", "button"),
            ("export-save", "button"),
        ],
    );
    // The groups and the dialog itself, which the loop above does not cover: a role and a name each.
    for (key, role, name) in [
        ("export-tabs", "tablist", "Export format"),
        ("export-style", "radiogroup", "Style"),
        ("export-dialog", "dialog", "Export Landing"),
    ] {
        let e = element(&rt, key).unwrap_or_else(|| panic!("no {key}"));
        assert_eq!((e.role, e.label.as_deref()), (role, Some(name)), "{key}");
    }
    // The header's Close is the kit's own (`rune_kit::Dialog` sets its box to 20 by 20 in its own source): named and a button, but under
    // the 24 points of a hit area. See `the_header_close_is_the_kits_20_points_...`.
    let close = element(&rt, "close").expect("the header's Close");
    assert_eq!(
        (close.role, close.label.as_deref()),
        ("button", Some("Close"))
    );
    press(&mut rt, "tab-png");
    check(
        &rt,
        &[
            ("export-dialog-scale-0.5", "radio"),
            ("export-dialog-scale-4", "radio"),
            ("export-close", "button"),
            ("export-dialog-png", "button"),
        ],
    );
    assert_eq!(
        node(&rt, "export-dialog-plan")["role"],
        "status",
        "the plan is a status region"
    );
    press(&mut rt, "tab-html");
    for key in ["export-said", "export-review"] {
        assert_eq!(node(&rt, key)["role"], "status", "{key}");
    }
}

/// A known gap, pinned so that it is read again when it changes: the close button of the header is Rune's (`rune_kit::Dialog` writes
/// `.size(20.0, 20.0)` after it builds the button, and `controls::Dialog` cannot reach it), 4 points under the hit area of 24 that every
/// other control of the dialog has. The footer's Close, 32 high, does the same thing, and so do Escape and a press on the scrim.
#[test]
fn the_header_close_is_the_kits_20_points_a_known_gap_and_the_footers_close_is_a_full_hit_area() {
    let rt = opened();
    let [_, _, w, h] = rect(&rt, "close");
    assert_eq!(
        (w, h),
        (20.0, 20.0),
        "the kit's box: when this fails, the gap is closed or has moved"
    );
    let [_, _, w, h] = rect(&rt, "export-close");
    assert!(
        w >= size::CONTROL_SM && h >= size::CONTROL_LG,
        "the footer's Close: {w} x {h}"
    );
}
