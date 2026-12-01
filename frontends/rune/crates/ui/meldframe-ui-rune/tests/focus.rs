//! The focus rules of E8.3.1, held against the web copy's: what `createHandoff` (`packages/web-chrome/src/handoff.test.ts`) and the
//! React overlays say, in the terms of Rune's modal stack. A dialog traps the focus, closes on Escape and gives the focus back to
//! its opener; a menu that nothing passed to gives it back to its trigger; a menu row that opens a dialog leaves the focus to the
//! dialog and the dialog gives it back to the menu's trigger; what a palette entry opens does the same for the palette's opener; an
//! overlay forgets the last close when it opens again; and an opener that left the page does not leave the focus on something that
//! is gone. The scene is `gallery::Kind::Handoff`: a menu, three buttons and three dialogs.

use meldframe_ui_rune::bound::Theme;
use meldframe_ui_rune::gallery::{Gallery, Kind, Six, runtime};
use rune::{Key, KeyEvent, Mods, Runtime};

fn scene() -> Runtime<Gallery> {
    runtime(Gallery::new(Kind::Handoff, Six::Default, Theme::Dark))
}

fn key(rt: &mut Runtime<Gallery>, key: Key, shift: bool) {
    rt.key(KeyEvent {
        key,
        mods: Mods {
            shift,
            ..Mods::default()
        },
    });
    rt.frame(0.0);
    rt.frame(0.0);
}

fn press(rt: &mut Runtime<Gallery>, k: Key) {
    key(rt, k, false);
}

/// Let the exit transitions of a closed overlay finish, as a window's frames do.
fn settle(rt: &mut Runtime<Gallery>) {
    for _ in 0..30 {
        rt.frame(1.0 / 60.0);
    }
}

fn focused(rt: &Runtime<Gallery>) -> Option<String> {
    rt.elements()
        .into_iter()
        .find(|e| e.focused)
        .and_then(|e| e.key)
}

fn click(rt: &mut Runtime<Gallery>, key: &str) {
    let (x, y) = rt.find(key).unwrap_or_else(|| panic!("no element {key}"));
    rt.pointer_down(x, y);
    rt.pointer_up(x, y);
    rt.frame(0.0);
    rt.frame(0.0);
}

/// Tab until `key` has the focus (the order of the page is the menu, Export, Palette, Other).
fn tab_to(rt: &mut Runtime<Gallery>, target: &str) {
    for _ in 0..8 {
        if focused(rt).as_deref() == Some(target) {
            return;
        }
        press(rt, Key::Tab);
    }
    panic!("Tab did not reach {target}: {:?}", focused(rt));
}

fn open_export(rt: &mut Runtime<Gallery>) {
    tab_to(rt, "export-button");
    press(rt, Key::Enter);
    assert_eq!(rt.state.dialog, Some("export"));
}

fn open_menu(rt: &mut Runtime<Gallery>) {
    tab_to(rt, "menu-button");
    press(rt, Key::Enter);
    assert!(rt.state.menu_open);
}

const IN_EXPORT: [&str; 3] = ["export-copy", "export-done", "close"];

#[test]
fn a_dialog_traps_the_focus_for_tab_and_shift_tab_and_the_page_under_it_takes_no_press() {
    let mut rt = scene();
    open_export(&mut rt);
    assert!(
        IN_EXPORT.contains(&focused(&rt).unwrap_or_default().as_str()),
        "the dialog opens on its content: {:?}",
        focused(&rt)
    );
    let mut seen = Vec::new();
    for _ in 0..7 {
        press(&mut rt, Key::Tab);
        seen.push(focused(&rt).unwrap_or_default());
    }
    for _ in 0..4 {
        key(&mut rt, Key::Tab, true);
        seen.push(focused(&rt).unwrap_or_default());
    }
    assert!(
        seen.iter().all(|k| IN_EXPORT.contains(&k.as_str())),
        "the focus left the dialog: {seen:?}"
    );
    assert_eq!(
        seen.iter().collect::<std::collections::BTreeSet<_>>().len(),
        3,
        "and it visits all three controls: {seen:?}"
    );
    // The page under it is inert: a press on a control there is a press on the scrim, which asks for the close.
    click(&mut rt, "other-button");
    assert_eq!(rt.state.log, ["close:export"], "{:?}", rt.state.log);
}

#[test]
fn escape_closes_a_dialog_and_the_focus_goes_back_to_its_opener_whichever_way_it_closes() {
    // Escape; the dialog's own button; the close button; the keyboard and the pointer as what opened it.
    for how in ["escape", "done", "close-button", "pointer-escape"] {
        let mut rt = scene();
        if how == "pointer-escape" {
            click(&mut rt, "export-button");
            assert_eq!(rt.state.dialog, Some("export"));
        } else {
            open_export(&mut rt);
        }
        match how {
            "escape" | "pointer-escape" => {
                press(&mut rt, Key::Escape);
                assert_eq!(rt.state.log, ["close:export"], "{how}");
            }
            // The panel eases in: a press lands where the control is once it has settled.
            "done" => {
                settle(&mut rt);
                click(&mut rt, "export-done")
            }
            _ => {
                settle(&mut rt);
                click(&mut rt, "close")
            }
        }
        settle(&mut rt);
        assert_eq!(rt.state.dialog, None, "{how}");
        assert_eq!(focused(&rt).as_deref(), Some("export-button"), "{how}");
    }
}

#[test]
fn a_menu_that_nothing_passed_to_gives_the_focus_back_to_its_trigger() {
    for how in ["escape", "row"] {
        let mut rt = scene();
        open_menu(&mut rt);
        if how == "escape" {
            press(&mut rt, Key::Escape);
        } else {
            press(&mut rt, Key::Enter);
        }
        settle(&mut rt);
        assert!(!rt.state.menu_open, "{how}");
        assert_eq!(focused(&rt).as_deref(), Some("menu-button"), "{how}");
    }
}

#[test]
fn a_menu_row_that_opens_a_dialog_leaves_the_focus_to_the_dialog_which_gives_it_back_to_the_menu_trigger()
 {
    for close in ["escape", "cancel"] {
        let mut rt = scene();
        open_menu(&mut rt);
        press(&mut rt, Key::Down);
        press(&mut rt, Key::Enter);
        assert_eq!(rt.state.dialog, Some("confirm"));
        assert!(!rt.state.menu_open);
        // The menu did not take the focus back to its trigger over the dialog: the focus is inside the dialog.
        let inside = ["close", "cancel", "delete"];
        assert!(
            inside.contains(&focused(&rt).unwrap_or_default().as_str()),
            "{close}: the dialog has the focus: {:?}",
            focused(&rt)
        );
        if close == "escape" {
            press(&mut rt, Key::Escape);
        } else {
            settle(&mut rt);
            click(&mut rt, "cancel");
        }
        settle(&mut rt);
        assert_eq!(rt.state.dialog, None);
        assert_eq!(
            focused(&rt).as_deref(),
            Some("menu-button"),
            "{close}: the row went away with its menu, so the focus is the menu's trigger"
        );
    }
}

#[test]
fn an_overlay_forgets_the_last_close_when_it_opens_again() {
    let mut rt = scene();
    // The menu hands the focus on to the confirm dialog, which gives it back to the menu's trigger.
    open_menu(&mut rt);
    press(&mut rt, Key::Down);
    press(&mut rt, Key::Enter);
    press(&mut rt, Key::Escape);
    settle(&mut rt);
    assert_eq!(focused(&rt).as_deref(), Some("menu-button"));
    // The next dialog is opened from another button and gives the focus back to that one, not to the menu's trigger.
    open_export(&mut rt);
    press(&mut rt, Key::Escape);
    settle(&mut rt);
    assert_eq!(focused(&rt).as_deref(), Some("export-button"));
}

#[test]
fn a_palette_entry_that_opens_a_dialog_hands_the_focus_on_to_the_palettes_opener() {
    let mut rt = scene();
    tab_to(&mut rt, "palette-button");
    press(&mut rt, Key::Enter);
    assert_eq!(rt.state.dialog, Some("palette"));
    tab_to(&mut rt, "palette-delete");
    press(&mut rt, Key::Enter);
    // The palette is replaced by the dialog its entry opens, in one change, and the dialog is where the focus is.
    assert_eq!(rt.state.dialog, Some("confirm"));
    assert!(
        ["close", "cancel", "delete"].contains(&focused(&rt).unwrap_or_default().as_str()),
        "{:?}",
        focused(&rt)
    );
    press(&mut rt, Key::Escape);
    settle(&mut rt);
    assert_eq!(rt.state.dialog, None);
    assert_eq!(
        focused(&rt).as_deref(),
        Some("palette-button"),
        "the palette's opener, not the entry that went away"
    );
}

#[test]
fn an_opener_that_left_the_page_does_not_leave_the_focus_on_something_that_is_gone() {
    let mut rt = scene();
    open_export(&mut rt);
    rt.update(|g, _| g.hide_export = true);
    rt.frame(0.0);
    press(&mut rt, Key::Escape);
    settle(&mut rt);
    assert_eq!(rt.state.dialog, None);
    let now = focused(&rt);
    let present: Vec<_> = rt.elements().into_iter().filter_map(|e| e.key).collect();
    assert!(
        now.as_ref().is_none_or(|k| present.contains(k)),
        "{now:?} is gone"
    );
    // The page is usable: Tab reaches a control.
    press(&mut rt, Key::Tab);
    assert!(focused(&rt).is_some());
}

#[test]
fn a_dialog_is_a_modal_named_for_its_title_with_its_description_and_a_close_button() {
    let rt = runtime(Gallery::new(Kind::Dialog, Six::Default, Theme::Dark));
    let tree = rt.accessibility_json().to_string();
    assert!(tree.contains("\"name\":\"Delete file?\""), "{tree}");
    assert!(tree.contains("It is removed from the workspace."), "{tree}");
    assert!(tree.contains("\"name\":\"Close\""), "{tree}");
    assert!(
        tree.contains("modal"),
        "the dialog says it is modal: {tree}"
    );
    // The page under it is hidden from the accessibility tree while it is open.
    assert!(
        !tree.contains("Delete file..."),
        "the opener is hidden behind it: {tree}"
    );
}

/// An empty title (text that came from a file, U9) never stops the view.
#[test]
fn a_dialog_with_an_empty_title_is_named_dialog() {
    use meldframe_ui_rune::controls::{Dialog, mount};
    use rune::{Cx, El, Env, col};
    fn page(_: &(), cx: &mut Cx<()>) -> El {
        let k = meldframe_ui_rune::bound::shared_kit(Theme::Dark);
        let mut layer = Vec::new();
        Dialog::new("d", "  ").open(true).build(&k, &mut layer);
        mount(cx, &k, col(), layer)
    }
    let mut rt = Runtime::new((), page, (360.0, 280.0), Env::new(true, 1.0));
    rt.frame(0.0);
    assert!(
        rt.accessibility_json()
            .to_string()
            .contains("\"name\":\"Dialog\"")
    );
}
