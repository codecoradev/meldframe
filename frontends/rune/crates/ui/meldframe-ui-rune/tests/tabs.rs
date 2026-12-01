//! The tabs (E8.3.1), headless: the selection follows the arrow keys as the web's tab list does (and Home and End), the selected tab
//! alone is in the Tab order, a disabled tab is skipped, a click and a key both select, the name of a tab carries its badge, and the
//! selected tab is drawn as the web client draws it. The looks that the tree dump cannot show are in `tests/pixels.rs`.

use meldframe_ui_rune::bound::{Colour, Theme};
use meldframe_ui_rune::gallery::{Gallery, Kind, Six, runtime};
use rune::{Key, KeyEvent, Mods, Runtime};

fn tabs() -> Runtime<Gallery> {
    runtime(Gallery::new(Kind::Tabs, Six::Default, Theme::Dark))
}

fn press(rt: &mut Runtime<Gallery>, key: Key) {
    rt.key(KeyEvent {
        key,
        mods: Mods::default(),
    });
    rt.frame(0.0);
}

fn focused(rt: &Runtime<Gallery>) -> Option<String> {
    rt.elements()
        .into_iter()
        .find(|e| e.focused)
        .and_then(|e| e.key)
}

fn tab(rt: &Runtime<Gallery>, id: &str) -> rune::ElementInfo {
    let key = format!("tab-{id}");
    rt.elements()
        .into_iter()
        .find(|e| e.key.as_deref() == Some(&key))
        .unwrap_or_else(|| panic!("no tab {id}"))
}

fn click(rt: &mut Runtime<Gallery>, key: &str) {
    let (x, y) = rt.find(key).expect("the tab");
    rt.pointer_down(x, y);
    rt.pointer_up(x, y);
    rt.frame(0.0);
}

#[test]
fn the_selected_tab_alone_is_in_the_tab_order() {
    let mut rt = tabs();
    // Nothing else on the page takes the focus, so Tab comes back to the same tab each time: the other tabs are not stops.
    for _ in 0..5 {
        press(&mut rt, Key::Tab);
        assert_eq!(focused(&rt).as_deref(), Some("tab-design"));
    }
    assert!(
        rt.state.log.is_empty(),
        "focusing the selected tab selects nothing new"
    );
    // The stop is the selected tab, whichever it is.
    let mut rt = tabs();
    rt.update(|g, _| g.tab = "activity".into());
    rt.frame(0.0);
    press(&mut rt, Key::Tab);
    assert_eq!(focused(&rt).as_deref(), Some("tab-activity"));
}

#[test]
fn the_arrows_move_the_selection_and_the_focus_skipping_the_disabled_tab_and_wrapping() {
    let mut rt = tabs();
    press(&mut rt, Key::Tab);
    let mut moves = 0;
    for (key, want) in [
        (Key::Right, "activity"),
        (Key::Right, "review"),
        // "archive" is disabled: the arrow goes past it, round to the first.
        (Key::Right, "design"),
        (Key::Left, "review"),
    ] {
        press(&mut rt, key);
        moves += 1;
        assert_eq!(rt.state.tab, want, "the selection");
        assert_eq!(
            rt.state.log.len(),
            moves,
            "one selection for each key: {:?}",
            rt.state.log
        );
        assert_eq!(
            rt.state.log.last().map(String::as_str),
            Some(&*format!("select:{want}")),
        );
        assert_eq!(focused(&rt).as_deref(), Some(&*format!("tab-{want}")));
    }
}

#[test]
fn home_and_end_select_the_first_and_the_last_enabled_tab() {
    let mut rt = tabs();
    press(&mut rt, Key::Tab);
    press(&mut rt, Key::End);
    assert_eq!(
        rt.state.tab, "review",
        "the last tab is disabled, so the last enabled one"
    );
    press(&mut rt, Key::Home);
    assert_eq!(rt.state.tab, "design");
}

#[test]
fn a_click_selects_and_a_disabled_tab_cannot_be_clicked() {
    let mut rt = tabs();
    click(&mut rt, "tab-activity");
    assert_eq!(rt.state.tab, "activity");
    assert_eq!(
        rt.state.log,
        ["select:activity"],
        "once, not once for the press and once for the focus"
    );
    click(&mut rt, "tab-archive");
    assert_eq!(rt.state.tab, "activity");
    assert_eq!(rt.state.log, ["select:activity"]);
}

#[test]
fn space_and_return_press_the_focused_tab() {
    for key in [Key::Text(" ".into()), Key::Enter] {
        let mut rt = tabs();
        press(&mut rt, Key::Tab);
        press(&mut rt, Key::Right);
        assert_eq!(rt.state.tab, "activity");
        // The app layer put another tab in the selection since; a key on the focused tab selects it again.
        rt.update(|g, _| {
            g.tab = "design".into();
            g.log.clear();
        });
        rt.frame(0.0);
        press(&mut rt, key);
        assert_eq!(rt.state.log, ["select:activity"]);
    }
}

#[test]
fn the_name_of_a_tab_carries_its_badge_and_what_it_counts() {
    let rt = tabs();
    let tree = rt.accessibility_json().to_string();
    for name in [
        "Design",
        "Activity 3 unread",
        "Review pending: unknown",
        "Archive",
    ] {
        assert!(
            tree.contains(&format!("\"name\":\"{name}\"")),
            "{name} in {tree}"
        );
    }
    assert!(
        tree.contains("\"role\":\"tab-list\"") && tree.contains("\"role\":\"tab\""),
        "{tree}"
    );
    assert!(
        tree.contains("selected"),
        "the selected tab says so: {tree}"
    );
}

#[test]
fn the_selected_tab_is_filled_with_hairline_and_the_others_have_no_fill() {
    let rt = tabs();
    let fill = |id| tab(&rt, id).fill.hex();
    let hairline = format!("{}ff", Colour::Hairline.value(Theme::Dark));
    assert_eq!(fill("design"), hairline);
    assert_eq!(fill("activity"), rune::Color::TRANSPARENT.hex());
    assert!(!tab(&rt, "archive").focusable && tab(&rt, "design").focusable);
}

#[test]
fn a_count_of_zero_draws_no_badge_and_adds_nothing_to_the_name() {
    let rt = tabs();
    let has_badge = |id: &str| {
        let tab = format!("tab-{id}");
        rt.elements()
            .iter()
            .any(|e| e.key.as_deref() == Some("badge") && e.path.contains(&tab))
    };
    assert!(!has_badge("design"), "the Design tab counts 0");
    assert!(
        has_badge("activity") && has_badge("review"),
        "a count and an unknown count are drawn"
    );
    let tree = rt.accessibility_json().to_string();
    assert!(tree.contains("\"name\":\"Design\""), "{tree}");
    assert!(!tree.contains("Design 0"), "{tree}");
}
