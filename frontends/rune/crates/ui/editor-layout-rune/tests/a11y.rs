//! The accessibility of the layout, read from the element tree and from the accessibility tree Rune builds from it: the names,
//! the roles, a hit area of 24 points or more for every control, the order the keyboard visits them in, and the focus ring
//! showing once the keyboard moves the focus.
//!
//! Not asserted here: the width, the offset and the colour of the ring (the tree says the ring is shown, not how it is drawn;
//! those are pixels), and what a screen reader says.

mod common;

use common::{SIZES, Shown, act, element, option_digit, rect, settle, window};
use meldframe_app::{Action, Tool};
use meldframe_ui_rune::bound::size;
use rune::edit::{Key, KeyEvent, Mods};
use rune::{ElementInfo, Runtime};

/// The size of the smallest hit area: the control-small token, 24 points.
const MIN_HIT: f32 = size::CONTROL_SM;

fn focusable(rt: &Runtime<Shown>) -> Vec<ElementInfo> {
    rt.elements().into_iter().filter(|e| e.focusable).collect()
}

fn press_tab(rt: &mut Runtime<Shown>) {
    rt.key(KeyEvent {
        key: Key::Tab,
        mods: Mods::default(),
    });
    settle(rt);
}

fn focused_key(rt: &Runtime<Shown>) -> Option<String> {
    rt.elements()
        .into_iter()
        .find(|e| e.focused)
        .and_then(|e| e.key)
}

#[test]
fn every_control_has_a_name_a_button_role_and_a_hit_area_of_24_points_or_more() {
    for (w, h) in SIZES {
        let mut rt = window((w, h));
        // The states with the most and the fewest controls: both cards open, and both folded.
        for folded in [false, true] {
            if folded {
                option_digit(&mut rt, "1");
                option_digit(&mut rt, "2");
            }
            let tree = rt.accessibility_tree();
            let controls = focusable(&rt);
            assert!(!controls.is_empty());
            for c in &controls {
                let key = c.key.as_deref().expect("a control has a key");
                assert!(
                    c.rect[2] >= MIN_HIT && c.rect[3] >= MIN_HIT,
                    "{w}x{h} {key}: {:?} is under {MIN_HIT} points",
                    c.rect
                );
                // The two tabs of the right card are tabs; every other control is a button.
                let role = if key.starts_with("tab-") {
                    "tab"
                } else {
                    "button"
                };
                assert_eq!(c.role, role, "{key}");
                let (_, node) = tree
                    .nodes
                    .iter()
                    .find(|(_, n)| n.author_id() == Some(key))
                    .unwrap_or_else(|| panic!("{key} is not in the accessibility tree"));
                assert!(
                    node.label().is_some_and(|l| !l.trim().is_empty()),
                    "{key} has no name"
                );
            }
        }
    }
}

#[test]
fn the_landmarks_and_the_status_are_named() {
    let rt = window(SIZES[0]);
    let named = |key: &str| element(&rt, key).and_then(|e| e.label.map(|l| (e.role, l)));
    assert_eq!(
        named("layers-card"),
        Some(("complementary", "Left panel".into()))
    );
    assert_eq!(
        named("right-card"),
        Some(("complementary", "Right panel".into()))
    );
    assert_eq!(named("toolbar"), Some(("toolbar", "Tools".into())));
    // The readout is a button now: it shows the percent, is named with it, and opens the zoom menu.
    assert_eq!(named("zoom"), Some(("button", "Zoom 100%".into())));
    assert_eq!(named("file-menu"), Some(("button", "File menu".into())));
    assert_eq!(named("frame-presets"), Some(("button", "New frame".into())));
    assert_eq!(named("shortcuts"), Some(("button", "Shortcuts".into())));
    assert_eq!(named("theme"), Some(("button", "Light theme".into())));
    // The connection is a polite live region (role status) whose text is the words of the state.
    let connection = element(&rt, "connection").expect("the connection");
    assert_eq!(connection.role, "status");
    let words: Vec<_> = rt
        .elements()
        .into_iter()
        .filter(|e| e.parent.is_some() && e.text.as_deref() == Some("Connected"))
        .collect();
    assert_eq!(words.len(), 1);
}

#[test]
fn the_keyboard_visits_the_controls_in_the_order_of_the_layout_and_the_ring_shows() {
    let mut rt = window(SIZES[0]);
    // Undo and Redo cannot be used yet, so they are not stops; the Layers card comes first (its File menu, then its toggle), then the
    // right card (its toggle, then its tabs: the kit's tab list is one stop, the selected tab, and the arrows move over the others),
    // then the bar (the tools and the New frame menu), the Shortcuts button, the theme switch and the zoom readout, the web copy's order.
    let usable = [
        "file-menu",
        "layers-toggle",
        "right-toggle",
        "tab-design",
        "tab-activity",
        "tool-select",
        "tool-frame",
        "tool-rectangle",
        "tool-ellipse",
        "tool-text",
        "frame-presets",
        "shortcuts",
        "theme",
        "zoom",
    ];
    let want = [
        "file-menu",
        "layers-toggle",
        "right-toggle",
        "tab-design",
        "tool-select",
        "tool-frame",
        "tool-rectangle",
        "tool-ellipse",
        "tool-text",
        "frame-presets",
        "shortcuts",
        "theme",
        "zoom",
    ];
    assert_eq!(
        focusable(&rt)
            .iter()
            .filter_map(|e| e.key.clone())
            .collect::<Vec<_>>(),
        usable
    );
    for key in want {
        press_tab(&mut rt);
        assert_eq!(focused_key(&rt).as_deref(), Some(key));
        let on = rt.elements().into_iter().find(|e| e.focused).unwrap();
        assert!(on.focus_visible, "{key}: the keyboard focus shows its ring");
    }
}

#[test]
fn a_control_that_cannot_be_used_is_disabled_for_a_screen_reader_and_is_no_stop() {
    let rt = window(SIZES[0]);
    let tree = rt.accessibility_tree();
    for key in ["undo", "redo"] {
        let (_, node) = tree
            .nodes
            .iter()
            .find(|(_, n)| n.author_id() == Some(key))
            .expect("in the tree");
        assert!(node.is_disabled(), "{key}");
        assert!(!element(&rt, key).unwrap().focusable, "{key}");
    }
}

#[test]
fn the_strip_the_bar_stands_in_takes_no_pointer_so_the_canvas_under_it_does() {
    let mut rt = window(SIZES[0]);
    // A point of the canvas beside the bar, inside the rows of the strip (clear of the Shortcuts button and the theme switch, which
    // stand at the left of the window), and one over the bar's own button.
    let bar = rect(&rt, "toolbar");
    let (x, y) = (450.0, bar[1] + bar[3] / 2.0);
    rt.pointer_down(x, y);
    rt.pointer_up(x, y);
    settle(&mut rt);
    assert_eq!(rt.state.canvas_presses, 1, "the press reached the canvas");
    let (bx, by) = rt.find("tool-frame").expect("a tool");
    rt.pointer_down(bx, by);
    rt.pointer_up(bx, by);
    settle(&mut rt);
    assert_eq!(
        rt.state.canvas_presses, 1,
        "a press on the bar's own button does not reach the canvas"
    );
}

/// The buttons of the bar, by key.
const BAR: [&str; 8] = [
    "tool-select",
    "tool-frame",
    "tool-rectangle",
    "tool-ellipse",
    "tool-text",
    "frame-presets",
    "undo",
    "redo",
];

#[test]
fn every_button_of_the_bar_is_a_36_point_square_with_a_name_and_a_glyph_and_no_text() {
    // The bar draws icons: each button is the largest icon button, named for a screen reader and for its tooltip, and holds no text of
    // its own, so a label cannot overflow it. Each tool is selected in turn so that both looks are judged.
    let mut rt = window(SIZES[0]);
    for tool in [
        Tool::Select,
        Tool::Frame,
        Tool::Rectangle,
        Tool::Ellipse,
        Tool::Text,
    ] {
        act(&mut rt, Action::SetTool { tool });
        for key in BAR {
            let button = element(&rt, key).expect("a button of the bar");
            assert_eq!(
                (button.rect[2], button.rect[3]),
                (36.0, 36.0),
                "{tool:?} selected: {key}"
            );
            assert!(button.label.is_some(), "{key} has a name");
            assert!(
                !rt.elements()
                    .into_iter()
                    .any(|e| e.path.starts_with(&format!("{}/", button.path)) && e.text.is_some()),
                "{key} shows no text"
            );
        }
    }
}

#[test]
fn return_and_space_both_press_a_button_of_the_layout_and_removing_that_would_be_seen_here() {
    use common::{key, tab_to};
    // A tool: Return, then Space, each from the keyboard focus, as the web client's native buttons answer both.
    let mut rt = window(SIZES[0]);
    tab_to(&mut rt, "tool-frame");
    key(&mut rt, Key::Enter);
    assert_eq!(rt.state.app.state().tool, Tool::Frame, "Return");
    act(&mut rt, Action::SetTool { tool: Tool::Select });
    tab_to(&mut rt, "tool-frame");
    key(&mut rt, Key::Text(" ".into()));
    assert_eq!(rt.state.app.state().tool, Tool::Frame, "Space");
    // A card toggle: Return folds the Layers card, Space opens it again.
    tab_to(&mut rt, "layers-toggle");
    key(&mut rt, Key::Enter);
    assert!(!rt.state.app.state().panels.layers, "Return");
    tab_to(&mut rt, "layers-toggle");
    key(&mut rt, Key::Text(" ".into()));
    assert!(rt.state.app.state().panels.layers, "Space");
}
