//! The layout of the editor root through its window with the real panels inside (E8.3.12, the Rune counterpart of
//! `packages/web-shell/scripts/layout-e2e.mjs`): at 1440 by 900 and 1280 by 800 the cards, the header, the tabs, the tool bar and the
//! status line are where the design puts them and nothing overlaps; the Activity tab widens the card; Option and 1 or 2 fold and open
//! the cards from the keyboard with the focus following the toggle; the question mark opens the sheet, which keeps the focus and gives
//! it back; a control inside a card is 24 points or more. `editor-layout-rune/tests` ask the same of the layout with made-up content
//! and `overlays.rs` and `keys.rs` of this crate walk the keys; what is new here is the real window. The web page's differences are
//! the known-gap test at the end; the menus, the Shortcuts button and the theme are `parity_chrome.rs`. Headless on Linux with the real app layer: no macOS window, no GPU, no screen reader.

use meldframe_app::{Action, Overlay, OverlayOp};
use meldframe_desktop::editor::Root;
use meldframe_desktop::headless;
use rune::{ElementInfo, Key, KeyEvent, Mods, PhysicalKeyCode};

#[allow(dead_code)]
mod common;
use common::design::*;

const SIZES: [(f32, f32); 2] = [(1440.0, 900.0), (1280.0, 800.0)];

fn open(size: (f32, f32)) -> Rt {
    let mut rt = headless::runtime_of(Root::Editor, size, || state(vec!["r1".into()]));
    settle(&mut rt);
    rt
}

fn rect(rt: &Rt, key: &str) -> [f32; 4] {
    must(rt, key).rect
}

fn overlap(a: [f32; 4], b: [f32; 4]) -> bool {
    a[0] < b[0] + b[2] && b[0] < a[0] + a[2] && a[1] < b[1] + b[3] && b[1] < a[1] + a[3]
}

fn right_of(r: [f32; 4]) -> f32 {
    r[0] + r[2]
}

fn bottom_of(r: [f32; 4]) -> f32 {
    r[1] + r[3]
}

/// Option and a digit, as a window reports the physical key.
fn option_digit(rt: &mut Rt, digit: char) {
    let code = if digit == '1' {
        PhysicalKeyCode::Digit1
    } else {
        PhysicalKeyCode::Digit2
    };
    rt.key_with(
        KeyEvent {
            key: Key::Text(digit.to_string()),
            mods: Mods {
                alt: true,
                ..Mods::default()
            },
        },
        code,
        None,
    );
    settle(rt);
}

fn question_mark(rt: &mut Rt) {
    rt.key_with(
        KeyEvent {
            key: Key::Text("?".into()),
            mods: Mods {
                shift: true,
                ..Mods::default()
            },
        },
        PhysicalKeyCode::Slash,
        None,
    );
    settle(rt);
}

fn gone(rt: &Rt, key: &str) -> bool {
    element(rt, key).is_none()
}

fn has_text(rt: &Rt, word: &str) -> bool {
    rt.elements().iter().any(|e| {
        !e.exiting && (e.text.as_deref() == Some(word) || e.label.as_deref() == Some(word))
    })
}

#[test]
fn at_both_sizes_the_cards_the_bar_and_the_status_line_are_where_the_design_puts_them_with_the_real_panels_inside()
 {
    for (w, h) in SIZES {
        let rt = open((w, h));
        let at = format!("{w}x{h}");
        let (left, right) = (rect(&rt, "layers-card"), rect(&rt, "right-card"));
        assert_eq!(
            [left[0], left[1], left[2], h - bottom_of(left)],
            [12.0, 12.0, 260.0, 12.0],
            "{at}: the Layers card: inset 12, 260 wide"
        );
        assert_eq!(
            [
                w - right_of(right),
                right[1],
                right[2],
                h - bottom_of(right)
            ],
            [12.0, 12.0, 288.0, 12.0],
            "{at}: the right card: inset 12, 288 wide"
        );
        for card in ["layers-card", "right-card"] {
            let e = must(&rt, card);
            assert_eq!(e.radius, 12.0, "{at}: {card} radius");
            assert!(e.border_color.is_some(), "{at}: {card} has its border");
        }
        assert_eq!(rect(&rt, "layers-header")[3], 52.0, "{at}: the left header");
        assert_eq!(rect(&rt, "right-header")[3], 52.0, "{at}: the right header");
        // The tabs, by their names: the Activity tab carries its count in its name.
        assert_eq!(
            must(&rt, "tab-design").label.as_deref(),
            Some("Design"),
            "{at}"
        );
        assert!(
            must(&rt, "tab-activity")
                .label
                .as_deref()
                .is_some_and(|l| l.starts_with("Activity")),
            "{at}"
        );
        assert!(!has_text(&rt, "Share"), "{at}: no Share");
        // The bar: centred, 20 from the bottom, 16 clear of both cards.
        let bar = rect(&rt, "toolbar");
        assert!(
            (bar[0] + bar[2] / 2.0 - w / 2.0).abs() < 1.0,
            "{at}: centred"
        );
        assert_eq!(h - bottom_of(bar), 20.0, "{at}: 20 from the bottom");
        assert!(
            bar[0] - right_of(left) >= 16.0 && right[0] - right_of(bar) >= 16.0,
            "{at}: 16 clear of the cards"
        );
        // Nothing overlaps: the cards, the bar, the connection and the zoom readout.
        let parts = ["layers-card", "right-card", "toolbar", "connection", "zoom"];
        for (i, a) in parts.iter().enumerate() {
            for b in &parts[i + 1..] {
                assert!(
                    !overlap(rect(&rt, a), rect(&rt, b)),
                    "{at}: {a} overlaps {b}"
                );
            }
        }
        // The real panels are inside the right card: the Variables section and the Properties panel start under the header.
        let card = right;
        for key in ["toggle-variables", "prop-name"] {
            let r = rect(&rt, key);
            assert!(
                r[0] >= card[0] && right_of(r) <= right_of(card) + 0.01,
                "{at}: {key} is inside the card's width: {r:?} in {card:?}"
            );
        }
    }
}

#[test]
fn the_activity_tab_widens_the_card_to_360_and_the_arrows_and_home_move_between_the_tabs() {
    for (w, h) in SIZES {
        let mut rt = open((w, h));
        let at = format!("{w}x{h}");
        tab_to_key(&mut rt, "tab-design");
        press(&mut rt, Key::Right);
        assert_eq!(
            rect(&rt, "right-card")[2],
            360.0,
            "{at}: the right card is 360 wide on Activity"
        );
        assert!(
            element(&rt, "activity").is_some() || has_text(&rt, "Checkpoints"),
            "{at}: the Activity panel is drawn"
        );
        assert_eq!(
            rect(&rt, "canvas-region")[2],
            w - 272.0 - 372.0,
            "{at}: the canvas gives way"
        );
        assert!(
            !overlap(rect(&rt, "toolbar"), rect(&rt, "right-card")),
            "{at}: the bar clears the wider card"
        );
        press(&mut rt, Key::Home);
        assert_eq!(
            rect(&rt, "right-card")[2],
            288.0,
            "{at}: 288 on Design again"
        );
        assert!(
            element(&rt, "properties").is_some(),
            "{at}: the Properties panel is back"
        );
    }
}

fn tab_to_key(rt: &mut Rt, key: &str) {
    for _ in 0..200 {
        press(rt, Key::Tab);
        if focused(rt).as_deref() == Some(key) {
            return;
        }
    }
    panic!("the focus never reached {key}");
}

/// Whether `e` is a control the pointer or a key presses.
fn is_control(e: &ElementInfo) -> bool {
    matches!(e.role, "button" | "tab" | "radio" | "switch" | "checkbox") && !e.exiting
}

#[test]
fn every_control_in_a_card_has_a_hit_area_of_24_points_or_more_on_both_tabs() {
    for (w, h) in SIZES {
        let mut rt = open((w, h));
        for tab in [false, true] {
            if tab {
                click(&mut rt, "tab-activity");
            }
            let small: Vec<String> = rt
                .elements()
                .into_iter()
                .filter(is_control)
                .filter(|e| e.rect[2] < 24.0 || e.rect[3] < 24.0)
                .map(|e| format!("{:?} {:?} {:?}", e.key, e.label, e.rect))
                .collect();
            assert!(
                small.is_empty(),
                "{w}x{h} activity={tab}: a hit area under 24 points: {small:?}"
            );
        }
    }
}

#[test]
fn option_1_and_option_2_fold_the_cards_into_the_two_52_point_cards_and_open_them_again() {
    for (w, h) in SIZES {
        let mut rt = open((w, h));
        let at = format!("{w}x{h}");
        option_digit(&mut rt, '1');
        let tl = rect(&rt, "top-left-card");
        assert_eq!(
            [tl[0], tl[1], tl[3]],
            [16.0, 16.0, 52.0],
            "{at}: the top left card"
        );
        assert!(gone(&rt, "layers-card"), "{at}: the Layers card is gone");
        option_digit(&mut rt, '2');
        let tr = rect(&rt, "top-right-card");
        assert_eq!(
            [w - right_of(tr), tr[1], tr[3]],
            [16.0, 16.0, 52.0],
            "{at}: the top right card"
        );
        assert!(gone(&rt, "right-card"), "{at}: the right card is gone");
        assert_eq!(
            pressed(&rt, "layers-toggle"),
            Some(false),
            "{at}: the toggle says it is folded"
        );
        option_digit(&mut rt, '1');
        assert!(
            element(&rt, "layers-card").is_some(),
            "{at}: the Layers card is back"
        );
        assert_eq!(rect(&rt, "layers-card")[2], 260.0);
        option_digit(&mut rt, '2');
        assert_eq!(
            rect(&rt, "right-card")[2],
            288.0,
            "{at}: and the right card"
        );
    }
}

#[test]
fn the_focus_follows_a_toggle_when_its_card_folds_and_again_when_it_opens() {
    // layout-e2e asks that the focus stay on the toggle of the card that folded (its folded form carries the same toggle) and again
    // when the card opens. Rune keeps a focus by the path of an element and the folded form is another element at another place, so
    // the toggle asks for the focus again once the change is on screen (`editor-layout-rune`, `controls::toggle`), with the ring
    // when the keyboard had it showing.
    let mut rt = open(SIZES[0]);
    for (toggle, folded, open_card) in [
        ("layers-toggle", "top-left-card", "layers-card"),
        ("right-toggle", "top-right-card", "right-card"),
    ] {
        tab_to_key(&mut rt, toggle);
        press(&mut rt, Key::Enter);
        assert!(element(&rt, folded).is_some(), "{toggle}: the card folded");
        assert_eq!(
            focused(&rt).as_deref(),
            Some(toggle),
            "{toggle}: the focus stayed on the toggle of the folded card"
        );
        press(&mut rt, Key::Enter);
        assert!(
            element(&rt, open_card).is_some(),
            "{toggle}: Return opens the card again"
        );
        assert_eq!(
            focused(&rt).as_deref(),
            Some(toggle),
            "{toggle}: and the focus is on the toggle of the open card"
        );
        // The key that follows is the toggle's again: Space folds it once more, with no Tab between.
        press(&mut rt, Key::Text(" ".into()));
        assert!(
            element(&rt, folded).is_some(),
            "{toggle}: Space folds it again from where the focus stayed"
        );
        click(&mut rt, toggle);
        assert!(
            element(&rt, open_card).is_some(),
            "{toggle}: the pointer opens the card again"
        );
    }
}

#[test]
fn the_question_mark_opens_the_sheet_from_the_page_and_not_from_a_card_which_keeps_the_plain_keys()
{
    let mut rt = open(SIZES[0]);
    // The web page keeps a plain key for what has the focus in a card (`data-owns-keys`): a question mark typed on a toggle is the
    // card's and opens nothing.
    tab_to_key(&mut rt, "layers-toggle");
    question_mark(&mut rt);
    assert!(
        element(&rt, "sheet").is_none(),
        "a question mark on a card's button opened the sheet"
    );
    // From the page, with nothing focused, it opens the sheet.
    let mut rt = open(SIZES[0]);
    assert_eq!(focused(&rt), None);
    question_mark(&mut rt);
    assert!(element(&rt, "sheet").is_some(), "the sheet is open");
    let inside = |rt: &Rt| {
        let sheet = must(rt, "sheet");
        rt.elements()
            .into_iter()
            .find(|e| e.focused)
            .is_some_and(|e| e.path.starts_with(&sheet.path))
    };
    assert!(inside(&rt), "the sheet took the focus");
    // Tab goes round inside it; nothing behind it is reached, so Escape cannot be sent from elsewhere.
    for _ in 0..12 {
        press(&mut rt, Key::Tab);
        assert!(inside(&rt), "Tab stayed in the sheet");
    }
    assert!(element(&rt, "sheet").is_some());
    press(&mut rt, Key::Escape);
    assert!(gone(&rt, "sheet"), "Escape closed it");
}

#[test]
fn a_sheet_opened_with_the_focus_on_a_toggle_gives_the_focus_back_to_it() {
    let mut rt = open(SIZES[0]);
    tab_to_key(&mut rt, "layers-toggle");
    // Opened as an entry of the palette is, by the app layer's overlay action, with the focus where it was.
    act(
        &mut rt,
        vec![Action::Overlay {
            op: OverlayOp::Open {
                overlay: Overlay::Help,
            },
        }],
    );
    assert!(element(&rt, "sheet").is_some(), "the sheet is open");
    press(&mut rt, Key::Escape);
    assert!(gone(&rt, "sheet"), "Escape closed it");
    assert_eq!(
        focused(&rt).as_deref(),
        Some("layers-toggle"),
        "the focus went back to the control that had it"
    );
}

// ---- the chrome the web layout has (E8.3.12 chrome gaps; the menus, the sheet button and the theme are `parity_chrome.rs`) ------------

#[test]
fn the_buttons_of_the_bar_are_36_by_36_icon_buttons_with_a_name_each_and_the_bar_stays_clear_of_the_cards()
 {
    for (w, h) in SIZES {
        let mut rt = open((w, h));
        let at = format!("{w}x{h}");
        let keys = [
            "tool-select",
            "tool-frame",
            "tool-rectangle",
            "tool-ellipse",
            "tool-text",
            "frame-presets",
            "undo",
            "redo",
        ];
        for key in keys {
            let e = must(&rt, key);
            assert_eq!(
                (e.rect[2], e.rect[3]),
                (36.0, 36.0),
                "{at}: {key} is 36 by 36 (layout-e2e)"
            );
            assert!(
                e.label.as_deref().is_some_and(|l| !l.trim().is_empty()),
                "{at}: {key} has a name"
            );
        }
        // Every button of the bar is that size, and the bar holds nothing else that presses.
        let bar = must(&rt, "toolbar");
        let sizes: Vec<(String, f32, f32)> = rt
            .elements()
            .into_iter()
            .filter(|e| e.role == "button" && !e.exiting && e.path.starts_with(&bar.path))
            .map(|e| (e.key.clone().unwrap_or_default(), e.rect[2], e.rect[3]))
            .collect();
        assert_eq!(sizes.len(), 8, "{at}: eight buttons in the bar: {sizes:?}");
        assert!(
            sizes.iter().all(|s| (s.1, s.2) == (36.0, 36.0)),
            "{at}: {sizes:?}"
        );
        // The names a person and a screen reader get are the tools' own words.
        let names: Vec<String> = keys[..5]
            .iter()
            .map(|k| must(&rt, k).label.unwrap_or_default())
            .collect();
        assert_eq!(
            names,
            ["Select", "Frame", "Rectangle", "Ellipse", "Text"],
            "{at}"
        );
        // 8 padding and 4 between, as the web bar: the bar is as high as a button and the padding.
        assert_eq!(bar.rect[3], 36.0 + 16.0, "{at}: the bar's height");
        // A press still sets the tool.
        click(&mut rt, "tool-ellipse");
        assert_eq!(pressed(&rt, "tool-ellipse"), Some(true), "{at}");
        assert_eq!(pressed(&rt, "tool-select"), Some(false), "{at}");
    }
}
