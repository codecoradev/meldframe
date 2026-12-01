//! The menu and the popover (E8.3.1), headless: how they open and close, where the focus goes, the arrow order, a disabled row, and
//! what the accessibility tree says. Where the focus goes when one closes is also in `tests/focus.rs`. How they are drawn (the
//! surface, the row highlight, the edge) is in the goldens and `tests/pixels.rs`.

use meldframe_ui_rune::bound::Theme;
use meldframe_ui_rune::controls::{Button, Menu, MenuItem, Popover, mount};
use meldframe_ui_rune::gallery::{Gallery, Kind, Six, runtime};
use rune::{Cx, El, Env, Key, KeyEvent, Mods, Runtime, col};

fn menu() -> Runtime<Gallery> {
    runtime(Gallery::new(Kind::Menu, Six::Default, Theme::Dark))
}

fn popover() -> Runtime<Gallery> {
    runtime(Gallery::new(Kind::Popover, Six::Default, Theme::Dark))
}

fn press(rt: &mut Runtime<Gallery>, key: Key) {
    rt.key(KeyEvent {
        key,
        mods: Mods::default(),
    });
    rt.frame(0.0);
    rt.frame(0.0);
}

fn focused(rt: &Runtime<Gallery>) -> Option<String> {
    rt.elements()
        .into_iter()
        .find(|e| e.focused)
        .and_then(|e| e.key)
}

fn click_at(rt: &mut Runtime<Gallery>, x: f32, y: f32) {
    rt.pointer_down(x, y);
    rt.pointer_up(x, y);
    rt.frame(0.0);
    rt.frame(0.0);
}

fn click(rt: &mut Runtime<Gallery>, key: &str) {
    let (x, y) = rt.find(key).unwrap_or_else(|| panic!("no element {key}"));
    click_at(rt, x, y);
}

/// The menu closed, then opened the way a person does with the keyboard: Tab to the trigger, Return.
fn opened_by_keyboard() -> Runtime<Gallery> {
    let mut rt = menu();
    press(&mut rt, Key::Escape);
    assert!(!rt.state.menu_open);
    rt.update(|g, _| g.log.clear());
    press(&mut rt, Key::Tab);
    assert_eq!(focused(&rt).as_deref(), Some("menu-button"));
    press(&mut rt, Key::Enter);
    assert!(rt.state.menu_open);
    rt
}

#[test]
fn a_menu_opened_from_the_keyboard_has_the_focus_on_its_first_row_and_says_so() {
    let rt = opened_by_keyboard();
    assert_eq!(focused(&rt).as_deref(), Some("rename"));
    let tree = rt.accessibility_json().to_string();
    for name in ["Rename", "Duplicate", "Export", "Delete"] {
        assert!(
            tree.contains(&format!("\"name\":\"{name}\"")),
            "{name}: {tree}"
        );
    }
    assert!(
        tree.contains("\"role\":\"menu\"") && tree.contains("menu-item"),
        "{tree}"
    );
    assert!(
        tree.contains("expanded"),
        "the trigger says it is open: {tree}"
    );
}

#[test]
fn the_arrows_move_over_the_rows_wrap_and_skip_the_disabled_row() {
    let mut rt = opened_by_keyboard();
    for (key, want) in [
        (Key::Down, "duplicate"),
        // "export" is disabled: the arrow goes past it.
        (Key::Down, "delete"),
        (Key::Down, "rename"),
        (Key::Up, "delete"),
        (Key::Up, "duplicate"),
    ] {
        press(&mut rt, key);
        assert_eq!(focused(&rt).as_deref(), Some(want));
    }
}

#[test]
fn return_and_space_pick_the_focused_row_and_the_focus_goes_back_to_the_trigger() {
    for key in [Key::Enter, Key::Text(" ".into())] {
        let mut rt = opened_by_keyboard();
        press(&mut rt, Key::Down);
        press(&mut rt, key);
        assert_eq!(rt.state.log, ["select:duplicate"]);
        assert!(!rt.state.menu_open, "the shell closed it");
        assert_eq!(focused(&rt).as_deref(), Some("menu-button"));
    }
}

#[test]
fn a_click_on_a_row_picks_it_and_a_click_on_the_disabled_row_picks_nothing() {
    let mut rt = menu();
    click(&mut rt, "export");
    assert!(rt.state.log.is_empty(), "{:?}", rt.state.log);
    assert!(rt.state.menu_open, "the menu stays open");
    click(&mut rt, "delete");
    assert_eq!(rt.state.log, ["select:delete"]);
    assert!(!rt.state.menu_open);
}

#[test]
fn escape_and_a_press_outside_ask_for_the_close_and_the_focus_goes_back_to_the_trigger() {
    let mut rt = opened_by_keyboard();
    press(&mut rt, Key::Escape);
    assert_eq!(rt.state.log, ["close"]);
    assert!(!rt.state.menu_open);
    assert_eq!(focused(&rt).as_deref(), Some("menu-button"));
    let mut rt = menu();
    let (w, h) = rt.window_viewport();
    click_at(&mut rt, w - 4.0, h - 4.0);
    assert_eq!(rt.state.log, ["close"]);
    assert_eq!(focused(&rt).as_deref(), Some("menu-button"));
}

#[test]
fn a_popover_has_a_name_a_description_and_a_close_button_and_leaves_the_focus_where_it_was() {
    let rt = popover();
    let tree = rt.accessibility_json().to_string();
    assert!(tree.contains("\"name\":\"Share link\""), "{tree}");
    assert!(
        tree.contains("Anyone with the link can view the file."),
        "{tree}"
    );
    assert!(tree.contains("\"name\":\"Close\""), "{tree}");
    assert_eq!(focused(&rt), None, "opening a popover takes no focus");
}

#[test]
fn the_tab_order_of_a_popover_is_its_trigger_then_its_controls() {
    let mut rt = popover();
    let mut order = Vec::new();
    for _ in 0..3 {
        press(&mut rt, Key::Tab);
        order.push(focused(&rt).unwrap_or_default());
    }
    assert_eq!(order, ["share-button", "close", "copy"]);
}

#[test]
fn escape_the_close_button_and_a_press_outside_close_a_popover_and_the_focus_goes_back_to_the_trigger()
 {
    // Escape with the focus on the trigger, and with it inside the popover.
    for tabs in [1, 3] {
        let mut rt = popover();
        for _ in 0..tabs {
            press(&mut rt, Key::Tab);
        }
        press(&mut rt, Key::Escape);
        assert_eq!(rt.state.log, ["close"], "after {tabs} tabs");
        assert!(!rt.state.popover_open);
        if tabs == 3 {
            assert_eq!(focused(&rt).as_deref(), Some("share-button"));
        }
    }
    let mut rt = popover();
    click(&mut rt, "close");
    assert_eq!(rt.state.log, ["close"]);
    assert_eq!(focused(&rt).as_deref(), Some("share-button"));
    // A press outside, with the focus inside the popover: it asks for the close and the focus goes back to the trigger.
    let mut rt = popover();
    for _ in 0..3 {
        press(&mut rt, Key::Tab);
    }
    assert_eq!(focused(&rt).as_deref(), Some("copy"));
    let (w, h) = rt.window_viewport();
    click_at(&mut rt, w - 4.0, h - 4.0);
    assert_eq!(rt.state.log, ["close"]);
    assert_eq!(focused(&rt).as_deref(), Some("share-button"));
}

/// An empty label (text that came from a file, U9) never stops the view: a row is "Menu item" and a popover "Popover".
#[test]
fn an_empty_label_names_a_menu_row_and_a_popover_by_what_it_is() {
    fn page(_: &(), cx: &mut Cx<()>) -> El {
        let k = meldframe_ui_rune::bound::shared_kit(Theme::Dark);
        let mut layer = Vec::new();
        let menu = Menu::new("m", " ", Button::new("mb", "Menu").build(&k))
            .item(MenuItem::new("row", ""))
            .open(true)
            .build(&k, &mut layer);
        let pop = Popover::new("p", Button::new("pb", "Pop").build(&k))
            .title("\t")
            .open(true)
            .build(&k, &mut layer);
        mount(cx, &k, col().child(menu).child(pop), layer)
    }
    let mut rt = Runtime::new((), page, (360.0, 280.0), Env::new(true, 1.0));
    rt.frame(0.0);
    let tree = rt.accessibility_json().to_string();
    for name in ["Menu item", "Popover"] {
        assert!(
            tree.contains(&format!("\"name\":\"{name}\"")),
            "{name} in {tree}"
        );
    }
}

/// A row of the menu is a control high (32), as the web `Menu` row is (`h-(--mf-size-control-lg)`, DESIGN.md 5.1): the kit's own row
/// is 28, so this fails when the menu does not set the height of its rows.
#[test]
fn a_menu_row_is_as_high_as_a_control_and_the_rows_follow_one_another() {
    use meldframe_ui_rune::bound::size;
    let rt = menu();
    let rows: Vec<[f32; 4]> = ["rename", "duplicate", "export", "delete"]
        .iter()
        .map(|k| {
            rt.elements()
                .into_iter()
                .find(|e| e.key.as_deref() == Some(*k))
                .unwrap_or_else(|| panic!("no row {k}"))
                .rect
        })
        .collect();
    for (row, key) in rows.iter().zip(["rename", "duplicate", "export", "delete"]) {
        assert_eq!(row[3], size::CONTROL_LG, "{key}");
    }
    for pair in rows.windows(2) {
        assert_eq!(
            pair[1][1],
            pair[0][1] + size::CONTROL_LG,
            "no gap between rows"
        );
    }
}
