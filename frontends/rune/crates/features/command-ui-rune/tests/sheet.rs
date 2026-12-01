//! The shortcut sheet (E8.3.10), headless: it lists every group, row and key that the app layer's sheet data has, for either
//! platform; the focus goes into it when it opens and back to where it was when it closes; Escape and `?` close it; and a long name
//! does not run over the card. The tree is a golden for each theme and platform; how the card is drawn is read in `tests/pixels.rs`.

use command_ui_rune::Sheet;
use meldframe_app::keys::sheet::{SheetGroup, SheetRow, sheet};
use meldframe_ui_rune::bound::{self, Theme};
use meldframe_ui_rune::controls::{Button, mount};
use meldframe_ui_rune::gallery::dump_of;
use rune::{Cx, El, Env, Key, KeyEvent, Mods, Runtime, row};
use serde_json::{Value, json};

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
    rune::text::set_system_fonts(false);
    let state = Page {
        open,
        theme,
        groups,
        log: Vec::new(),
    };
    let mut rt = Runtime::new(
        state,
        view,
        (420.0, 640.0),
        Env::new(theme == Theme::Dark, 1.0),
    );
    for _ in 0..4 {
        rt.frame(0.0);
    }
    rt
}

fn app_sheet(mac: bool) -> Vec<SheetGroup> {
    sheet(mac, true)
}

fn press(rt: &mut Runtime<Page>, key: Key) {
    rt.key(KeyEvent {
        key,
        mods: Mods::default(),
    });
    rt.frame(0.0);
    rt.frame(0.0);
}

fn focused(rt: &Runtime<Page>) -> Option<String> {
    rt.elements()
        .into_iter()
        .find(|e| e.focused)
        .and_then(|e| e.key)
}

fn texts(rt: &Runtime<Page>) -> Vec<String> {
    rt.elements().into_iter().filter_map(|e| e.text).collect()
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
fn a_long_name_is_cut_inside_the_card_and_its_keys_stay_in_view() {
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
}

fn golden(name: &str, value: &Value) {
    let mut text = serde_json::to_string_pretty(value).expect("json");
    text.push('\n');
    let file = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("tests/golden")
        .join(name);
    if std::env::var_os("MELDFRAME_UPDATE_GOLDEN").is_some() {
        std::fs::write(&file, &text).expect("the golden is written");
        return;
    }
    let want = std::fs::read_to_string(&file).unwrap_or_else(|e| {
        panic!(
            "{}: {e}; MELDFRAME_UPDATE_GOLDEN=1 writes it",
            file.display()
        )
    });
    assert!(
        want == text,
        "{name} differs from its golden; MELDFRAME_UPDATE_GOLDEN=1 writes it"
    );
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
