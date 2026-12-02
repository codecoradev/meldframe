//! The shortcut sheet (E8.3.10), headless: it lists every group, row and key that the app layer's sheet data has, for either
//! platform; the focus goes into it when it opens and back to where it was when it closes; Escape and `?` close it; and a long name
//! wraps inside the card instead of running over it, its keys under it when they do not fit beside it. The tree is a golden for each theme and platform; how the card is drawn is read in `tests/pixels.rs`.

#[allow(dead_code)]
mod common;

use command_ui_rune::Sheet;
use common::{focused, golden, press, texts};
use meldframe_app::keys::sheet::{SheetGroup, SheetRow, sheet};
use meldframe_ui_rune::bound::{self, Theme};
use meldframe_ui_rune::controls::{Button, mount};
use meldframe_ui_rune::gallery::dump_of;
use rune::{Cx, El, Env, Key, Runtime, row, text};
use serde_json::json;

/// The page: an opener button and the sheet, when it is open.
struct Page {
    open: bool,
    theme: Theme,
    groups: Vec<SheetGroup>,
    log: Vec<String>,
}

fn view(p: &Page, cx: &mut Cx<Page>) -> El {
    let k = bound::shared_kit(p.theme);
    let mut layer = Vec::new();
    let opener = Button::new("opener", "Shortcuts")
        .on_press(|p: &mut Page| p.open = true)
        .build(&k);
    if p.open {
        Sheet::new(&p.groups).build(&k, &mut layer, |p: &mut Page| {
            p.open = false;
            p.log.push("close".into());
        });
    }
    mount(cx, &k, row().padding(16.0).child(opener), layer)
}

fn page(theme: Theme, groups: Vec<SheetGroup>, open: bool) -> Runtime<Page> {
    page_in(theme, groups, open, (420.0, 640.0))
}

fn page_in(theme: Theme, groups: Vec<SheetGroup>, open: bool, window: (f32, f32)) -> Runtime<Page> {
    rune::text::set_system_fonts(false);
    let state = Page {
        open,
        theme,
        groups,
        log: Vec::new(),
    };
    let mut rt = Runtime::new(state, view, window, Env::new(theme == Theme::Dark, 1.0));
    for _ in 0..4 {
        rt.frame(0.0);
    }
    rt
}

fn app_sheet(mac: bool) -> Vec<SheetGroup> {
    sheet(mac, true)
}

#[test]
fn every_group_row_and_key_of_the_apps_sheet_is_drawn_for_each_platform() {
    for mac in [false, true] {
        let rt = page(Theme::Dark, app_sheet(mac), true);
        let shown = texts(&rt);
        let mut rows = 0;
        for g in app_sheet(mac) {
            assert!(shown.contains(&g.title.to_owned()), "group {}", g.title);
            for r in g.rows {
                rows += 1;
                assert!(shown.contains(&r.name.to_owned()), "row {}", r.name);
                for key in &r.keys {
                    assert!(shown.contains(key), "key {key} of {}", r.name);
                }
            }
        }
        assert!(rows >= 20, "the sheet has {rows} rows");
    }
}

#[test]
fn a_mac_sheet_writes_the_command_key_and_the_other_the_control_key() {
    let on = |mac| texts(&page(Theme::Dark, app_sheet(mac), true)).join("|");
    assert!(on(false).contains("Ctrl+Z") && !on(false).contains('\u{2318}'));
    assert!(on(true).contains('\u{2318}') && !on(true).contains("Ctrl+Z"));
}

#[test]
fn the_sheet_is_a_dialog_named_keyboard_shortcuts_with_its_groups_as_text_and_a_close_button() {
    let rt = page(Theme::Dark, app_sheet(false), true);
    let tree = rt.accessibility_json().to_string();
    assert!(tree.contains("\"name\":\"Keyboard shortcuts\""), "{tree}");
    assert!(tree.contains("\"name\":\"Close shortcuts\""), "{tree}");
}

#[test]
fn the_focus_goes_into_the_sheet_when_it_opens_and_back_to_the_opener_when_it_closes() {
    for close in ["escape", "button", "question-mark"] {
        let mut rt = page(Theme::Dark, app_sheet(false), false);
        press(&mut rt, Key::Tab);
        assert_eq!(focused(&rt).as_deref(), Some("opener"));
        press(&mut rt, Key::Enter);
        assert!(rt.state.open);
        assert_eq!(
            focused(&rt).as_deref(),
            Some("sheet-close"),
            "the focus is in the sheet"
        );
        match close {
            "escape" => press(&mut rt, Key::Escape),
            "question-mark" => press(&mut rt, Key::Text("?".into())),
            _ => press(&mut rt, Key::Enter),
        }
        assert!(!rt.state.open, "{close} closed it");
        assert_eq!(
            focused(&rt).as_deref(),
            Some("opener"),
            "{close}: the focus is back"
        );
    }
}

#[test]
fn tab_stays_in_the_sheet_while_it_is_open() {
    let mut rt = page(Theme::Dark, app_sheet(false), false);
    press(&mut rt, Key::Tab);
    press(&mut rt, Key::Enter);
    for _ in 0..4 {
        press(&mut rt, Key::Tab);
        assert_eq!(
            focused(&rt).as_deref(),
            Some("sheet-close"),
            "nothing else in it takes the focus"
        );
    }
}

fn hostile() -> Vec<SheetGroup> {
    vec![SheetGroup {
        id: "g",
        title: "A group with a title that is a good deal longer than the card is wide, so that it must not run over",
        rows: vec![SheetRow {
            id: "r",
            name: "A row whose name is far longer than the card is wide and goes on and on and on and on and on and on",
            keys: vec!["Ctrl+Shift+Alt+Z".to_owned(), "Ctrl+Y".to_owned()],
        }],
    }]
}

#[test]
fn a_long_name_wraps_inside_the_card_and_its_keys_stay_in_view() {
    let rt = page(Theme::Dark, hostile(), true);
    let rect_of = |key: &str| {
        rt.elements()
            .into_iter()
            .find(|e| e.key.as_deref() == Some(key))
            .unwrap()
            .rect
    };
    let card = rect_of("sheet");
    let right = card[0] + card[2];
    for e in rt.elements() {
        if e.path.contains("/sheet/") && e.rect[2] > 0.0 {
            assert!(
                e.rect[0] + e.rect[2] <= right + 0.01,
                "{:?} runs over the card: {:?}",
                e.key,
                e.rect
            );
        }
    }
    let shown = texts(&rt);
    assert!(shown.contains(&"Ctrl+Shift+Alt+Z".to_owned()), "{shown:?}");
    // The name is whole, on several lines.
    let name = rt
        .elements()
        .into_iter()
        .find(|e| e.text.as_deref() == hostile()[0].rows.first().map(|r| r.name))
        .expect("the name is drawn whole");
    assert!(name.rect[3] > 2.0 * 17.0 - 0.5, "{:?}", name.rect);
}

/// The box of a row's name when `name` is drawn on one line with room to spare, in the font the sheet gives a row's name: the width
/// the text needs and the height of a line.
fn one_line(name: &str) -> (f32, f32) {
    rune::text::set_system_fonts(false);
    let mut rt = Runtime::new(
        name.to_owned(),
        |name: &String, _| {
            row().items_start().child(
                text(name.clone())
                    .font(bound::text_style(
                        bound::font_size::SMALL,
                        bound::font_weight::REGULAR,
                    ))
                    .nowrap(),
            )
        },
        (2000.0, 200.0),
        Env::new(true, 1.0),
    );
    rt.frame(0.0);
    let t = rt
        .elements()
        .into_iter()
        .find(|e| e.text.is_some())
        .expect("the probe draws its text");
    (t.rect[2], t.rect[3])
}

/// The narrowest a row's name may be drawn when it needs at least that much: a third of the card's content, about 13 characters of
/// the small type, so that a name is never left with the few letters that its keys leave it.
const NAME_FLOOR: f32 = 96.0;

#[test]
fn every_rows_name_has_the_room_for_its_text_at_the_size_of_the_golden_and_a_narrower_and_a_wider_window()
 {
    // 900 x 640 is the window of `tree_sheet.json` of the desktop; the others make the card shrink and leave it alone.
    for window in [
        (900.0, 640.0),
        (420.0, 640.0),
        (300.0, 640.0),
        (1600.0, 900.0),
    ] {
        for mac in [false, true] {
            let rt = page_in(Theme::Dark, app_sheet(mac), true, window);
            let els = rt.elements();
            let mut checked = 0;
            for g in app_sheet(mac) {
                for r in &g.rows {
                    let key = format!("row-{}", r.id);
                    let mark = format!("/{key}/");
                    let at = format!("{window:?} mac={mac} {}", r.name);
                    let row = els
                        .iter()
                        .find(|e| e.key.as_deref() == Some(key.as_str()))
                        .unwrap_or_else(|| panic!("{at}: no row"))
                        .rect;
                    let name = els
                        .iter()
                        .find(|e| e.text.as_deref() == Some(r.name) && e.path.contains(&mark))
                        .unwrap_or_else(|| panic!("{at}: no name"));
                    let chips: Vec<_> = els
                        .iter()
                        .filter(|e| {
                            e.path.contains(&mark)
                                && e.key.as_deref().is_some_and(|k| k.starts_with("key-"))
                        })
                        .collect();
                    assert_eq!(chips.len(), r.keys.len(), "{at}: a chip for each key");
                    let (need, line) = one_line(r.name);
                    let [x, y, w, h] = name.rect;
                    // The name's box holds its text: as many lines as the text needs at that width.
                    let lines = (need / w - 1e-3).ceil().max(1.0);
                    assert!(
                        h >= lines * line - 0.5,
                        "{at}: the name needs {lines} lines of {line} but its box is {w} x {h} for a text {need} wide"
                    );
                    assert!(
                        w >= need.min(NAME_FLOOR) - 0.01,
                        "{at}: the name is left {w} wide for a text {need} wide"
                    );
                    // Name and keys are inside the row, and the keys do not run over the name.
                    for b in std::iter::once(name).chain(chips.iter().copied()) {
                        let [bx, by, bw, bh] = b.rect;
                        assert!(
                            bx >= row[0] - 0.01
                                && bx + bw <= row[0] + row[2] + 0.01
                                && by >= row[1] - 0.01
                                && by + bh <= row[1] + row[3] + 0.01,
                            "{at}: {:?} {:?} is outside its row {row:?}",
                            b.key,
                            b.rect
                        );
                        if b.key.is_some() {
                            let apart = bx >= x + w - 0.01
                                || x >= bx + bw - 0.01
                                || by >= y + h - 0.01
                                || y >= by + bh - 0.01;
                            assert!(
                                apart,
                                "{at}: the keys {:?} run over the name {:?}",
                                b.rect, name.rect
                            );
                        }
                    }
                    checked += 1;
                }
            }
            assert!(checked >= 20, "{checked} rows checked");
        }
    }
}

#[test]
fn the_rows_of_a_group_follow_each_other_without_overlap_whatever_their_height() {
    let rt = page_in(Theme::Dark, app_sheet(false), true, (900.0, 640.0));
    let els = rt.elements();
    let mut last: Option<(String, f32)> = None;
    for g in app_sheet(false) {
        for r in &g.rows {
            let key = format!("row-{}", r.id);
            let [_, y, _, h] = els
                .iter()
                .find(|e| e.key.as_deref() == Some(key.as_str()))
                .unwrap()
                .rect;
            if let Some((before, bottom)) = &last {
                assert!(
                    y >= *bottom - 0.01,
                    "{key} starts at {y}, over {before} which ends at {bottom}"
                );
            }
            last = Some((key, y + h));
        }
    }
}

#[test]
fn the_sheet_is_a_golden_for_each_theme_and_platform_and_is_stable_across_two_runs() {
    let mut all = serde_json::Map::new();
    for theme in Theme::ALL {
        for mac in [false, true] {
            let a = dump_of(&page(theme, app_sheet(mac), true));
            let b = dump_of(&page(theme, app_sheet(mac), true));
            assert!(a == b, "two runs give the same dump");
            all.insert(
                format!("{}-{}", theme.name(), if mac { "mac" } else { "other" }),
                a,
            );
        }
    }
    golden("sheet.json", &json!({ "sheet": all }));
}
