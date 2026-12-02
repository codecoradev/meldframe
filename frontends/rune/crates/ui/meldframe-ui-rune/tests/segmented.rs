//! The segmented control (E8.3.7, for the Export section and the Properties panel), headless: the chosen segment alone is in the Tab
//! order, the arrows, Home and End move the choice and the focus once for each key and skip a disabled segment, a click and the
//! keys ask for a segment, a disabled one cannot be asked for, the group and each segment have a name, a role and a place in the
//! set, and the keys are made from the ids. The looks the tree dump cannot show (the ring) are in `tests/pixels.rs`.

use meldframe_ui_rune::bound::{Colour, Theme, size};
use meldframe_ui_rune::controls::{Segment, Segmented, mount};
use meldframe_ui_rune::gallery::{Gallery, Kind, Six, runtime};
use rune::{Cx, El, Env, Key, KeyEvent, Mods, Runtime, col};

fn scale() -> Runtime<Gallery> {
    runtime(Gallery::new(Kind::Segmented, Six::Default, Theme::Dark))
}

fn press(rt: &mut Runtime<Gallery>, key: Key) {
    rt.key(KeyEvent {
        key,
        mods: Mods::default(),
    });
    rt.frame(0.0);
}

fn focused<S>(rt: &Runtime<S>) -> Option<String> {
    rt.elements()
        .into_iter()
        .find(|e| e.focused)
        .and_then(|e| e.key)
}

fn click<S>(rt: &mut Runtime<S>, key: &str) {
    let (x, y) = rt.find(key).expect("the segment");
    rt.pointer_down(x, y);
    rt.pointer_up(x, y);
    rt.frame(0.0);
}

/// The node of the accessibility tree keyed `key`.
fn node<S>(rt: &Runtime<S>, key: &str) -> serde_json::Value {
    fn find(v: &serde_json::Value, key: &str) -> Option<serde_json::Value> {
        if v["key"] == key {
            return Some(v.clone());
        }
        v["children"].as_array()?.iter().find_map(|c| find(c, key))
    }
    find(&rt.accessibility_json(), key).unwrap_or_else(|| panic!("no node {key}"))
}

fn states(v: &serde_json::Value) -> Vec<&str> {
    v["states"].as_array().map_or(Vec::new(), |a| {
        a.iter().filter_map(|s| s.as_str()).collect()
    })
}

fn element<S>(rt: &Runtime<S>, key: &str) -> rune::ElementInfo {
    rt.elements()
        .into_iter()
        .find(|e| e.key.as_deref() == Some(key))
        .unwrap_or_else(|| panic!("no element {key}"))
}

#[test]
fn the_chosen_segment_alone_is_in_the_tab_order() {
    let mut rt = scale();
    for _ in 0..5 {
        press(&mut rt, Key::Tab);
        assert_eq!(focused(&rt).as_deref(), Some("scale-1"));
    }
    assert!(rt.state.log.is_empty(), "focusing asks for nothing");
    // The stop is the chosen segment, whichever it is.
    let mut rt = scale();
    rt.update(|g, _| g.segment = "3".into());
    rt.frame(0.0);
    press(&mut rt, Key::Tab);
    assert_eq!(focused(&rt).as_deref(), Some("scale-3"));
}

#[test]
fn the_arrows_move_the_choice_and_the_focus_once_for_each_key_skipping_the_disabled_segment_and_wrapping()
 {
    let mut rt = scale();
    press(&mut rt, Key::Tab);
    for (i, (key, want)) in [
        (Key::Right, "2"),
        (Key::Right, "3"),
        // "4" is disabled: the arrow goes past it, round to the first.
        (Key::Right, "0.5"),
        (Key::Left, "3"),
    ]
    .into_iter()
    .enumerate()
    {
        press(&mut rt, key);
        assert_eq!(rt.state.segment, want, "the choice");
        assert_eq!(
            rt.state.log.len(),
            i + 1,
            "one request for each key: {:?}",
            rt.state.log
        );
        assert_eq!(
            rt.state.log.last().map(String::as_str),
            Some(&*format!("segment:{want}"))
        );
        assert_eq!(focused(&rt).as_deref(), Some(&*format!("scale-{want}")));
    }
}

#[test]
fn home_and_end_ask_for_the_first_and_the_last_segment_that_can_be_used() {
    let mut rt = scale();
    press(&mut rt, Key::Tab);
    press(&mut rt, Key::End);
    assert_eq!(rt.state.segment, "3", "the last segment is disabled");
    press(&mut rt, Key::Home);
    assert_eq!(rt.state.segment, "0.5");
}

#[test]
fn a_click_and_the_keys_ask_for_a_segment_and_a_disabled_one_cannot_be_asked_for() {
    let mut rt = scale();
    click(&mut rt, "scale-2");
    assert_eq!(
        rt.state.log,
        ["segment:2"],
        "once, not once for the press and once for the focus"
    );
    click(&mut rt, "scale-4");
    assert_eq!(
        rt.state.log,
        ["segment:2"],
        "a disabled segment asks for nothing"
    );
    // Space and Return both ask, for the segment the focus is on.
    for key in [Key::Text(" ".into()), Key::Enter] {
        let mut rt = scale();
        press(&mut rt, Key::Tab);
        press(&mut rt, key.clone());
        assert_eq!(
            rt.state.log,
            ["segment:1"],
            "{key:?} asks for the focused segment"
        );
    }
}

#[test]
fn the_group_and_every_segment_have_a_name_a_role_and_a_place_in_the_set() {
    let rt = scale();
    let group = element(&rt, "scale");
    assert_eq!(group.role, "radiogroup");
    assert_eq!(group.label.as_deref(), Some("PNG scale"));
    let tree = node(&rt, "scale");
    assert_eq!(tree["role"], "radio-group");
    assert_eq!(tree["name"], "PNG scale");
    assert_eq!(tree["setSize"], 5);
    for (i, name) in ["0.5x", "1x", "2x", "3x", "4x"].into_iter().enumerate() {
        let id = name.trim_end_matches('x');
        let e = element(&rt, &format!("scale-{id}"));
        assert_eq!(e.role, "radio");
        assert_eq!(e.label.as_deref(), Some(name), "segment {}", i + 1);
        assert_eq!(
            e.focusable,
            id != "4",
            "only the disabled one takes no focus"
        );
        let n = node(&rt, &format!("scale-{id}"));
        assert_eq!(
            (n["role"].as_str(), n["name"].as_str()),
            (Some("radio-button"), Some(name))
        );
        assert_eq!(n["position"], i + 1, "the place in the set");
        let s = states(&n);
        assert_eq!(
            s.contains(&"checked"),
            id == "1",
            "{name}: only the chosen one is checked: {s:?}"
        );
        assert_eq!(s.contains(&"disabled"), id == "4", "{name}: {s:?}");
    }
}

#[test]
fn a_segment_is_a_hit_area_of_24_or_more_and_the_chosen_one_is_drawn_chosen() {
    let rt = scale();
    for id in ["0.5", "1", "2", "3", "4"] {
        let [_, _, w, h] = element(&rt, &format!("scale-{id}")).rect;
        assert!(
            w >= size::CONTROL_SM && h >= size::CONTROL_SM,
            "{id}: {w} x {h}"
        );
    }
    let theme = Theme::Dark;
    let fill = |id: &str| element(&rt, &format!("scale-{id}")).fill.hex();
    let chosen = format!("{}ff", Colour::ControlSelected.value(theme));
    assert_eq!(fill("1"), chosen, "the chosen segment");
    assert_ne!(fill("2"), chosen, "another segment");
    assert_eq!(
        element(&rt, "scale").fill.hex(),
        format!("{}ff", Colour::Field.value(theme)),
        "the track"
    );
}

/// A value that is none of the segments (the node holds one the control does not list) has no chosen segment, and the first is the
/// Tab stop, as the web's is.
#[test]
fn no_segment_is_chosen_for_a_value_it_does_not_list_and_the_first_takes_the_focus() {
    fn page(_: &(), cx: &mut Cx<()>) -> El {
        let k = meldframe_ui_rune::bound::shared_kit(Theme::Dark);
        let s = Segmented::new(
            "style",
            "Style",
            vec![Segment::new("a", "Alpha"), Segment::new("b", "Beta")],
            None,
        )
        .build(&k);
        mount(cx, &k, col().w_full().child(s), Vec::new())
    }
    let mut rt = Runtime::new((), page, (320.0, 80.0), Env::new(true, 1.0));
    rt.frame(0.0);
    rt.key(KeyEvent {
        key: Key::Tab,
        mods: Mods::default(),
    });
    rt.frame(0.0);
    assert_eq!(focused(&rt).as_deref(), Some("style-a"));
    for id in ["a", "b"] {
        let s = states(&node(&rt, &format!("style-{id}"))).join(",");
        assert!(
            s.contains("unchecked") && !s.replace("unchecked", "").contains("checked"),
            "{id} is not checked: {s}"
        );
    }
}

/// The key of a segment is made from its id and the group's, so a segment that moves keeps it, and an empty label never stops the view.
#[test]
fn keys_are_made_from_the_ids_and_an_empty_label_is_named_for_what_it_is() {
    fn page(_: &(), cx: &mut Cx<()>) -> El {
        let k = meldframe_ui_rune::bound::shared_kit(Theme::Dark);
        // The same two segments in the other order.
        let s = Segmented::new(
            "style",
            " ",
            vec![
                Segment::new("b", "\t"),
                Segment::new("a", "Alpha").named(""),
            ],
            Some("a"),
        )
        .build(&k);
        mount(cx, &k, col().w_full().child(s), Vec::new())
    }
    let mut rt = Runtime::new((), page, (320.0, 80.0), Env::new(true, 1.0));
    rt.frame(0.0);
    assert_eq!(element(&rt, "style-a").label.as_deref(), Some("Alpha"));
    assert_eq!(element(&rt, "style-b").label.as_deref(), Some("Option"));
    assert_eq!(element(&rt, "style").label.as_deref(), Some("Options"));
    // `a` is second in the row and is found by its id, not by its place.
    assert!(element(&rt, "style-a").rect[0] > element(&rt, "style-b").rect[0]);
}

/// A segment's label may come from a file (a mode's name is up to 256 characters). `wrapping` is the form for those: the row goes on
/// to a new line, no segment is under a hit area, and none passes the end of its line, whatever a label says.
fn row_of(labels: &[(&str, &str)], chosen: &str, wrapping: bool, width: f32) -> Runtime<()> {
    thread_local! {
        static LABELS: std::cell::RefCell<Vec<(String, String)>> = const { std::cell::RefCell::new(Vec::new()) };
        static WRAPPING: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
        static CHOSEN: std::cell::RefCell<String> = const { std::cell::RefCell::new(String::new()) };
    }
    fn page(_: &(), cx: &mut Cx<()>) -> El {
        let k = meldframe_ui_rune::bound::shared_kit(Theme::Dark);
        let segments = LABELS.with(|l| {
            l.borrow()
                .iter()
                .map(|(id, shown)| Segment::new(id.clone(), shown.clone()))
                .collect()
        });
        let chosen = CHOSEN.with(|c| c.borrow().clone());
        let mut s = Segmented::new("modes", "Mode", segments, Some(&chosen));
        if WRAPPING.get() {
            s = s.wrapping();
        }
        mount(cx, &k, col().w_full().child(s.build(&k)), Vec::new())
    }
    LABELS.set(
        labels
            .iter()
            .map(|(a, b)| ((*a).to_owned(), (*b).to_owned()))
            .collect(),
    );
    WRAPPING.set(wrapping);
    CHOSEN.set(chosen.to_owned());
    rune::text::set_system_fonts(false);
    let mut rt = Runtime::new((), page, (width, 400.0), Env::new(true, 1.0));
    for _ in 0..4 {
        rt.frame(0.0);
    }
    rt
}

/// The rect of the words of segment `id`.
fn text_rect<S>(rt: &Runtime<S>, id: &str) -> [f32; 4] {
    let key = format!("modes-{id}");
    rt.elements()
        .into_iter()
        .find(|e| e.text.is_some() && e.path.contains(&key))
        .unwrap_or_else(|| panic!("no words in {key}"))
        .rect
}

fn rect_of<S>(rt: &Runtime<S>, id: &str) -> [f32; 4] {
    element(rt, &format!("modes-{id}")).rect
}

#[test]
fn a_collection_of_sixteen_modes_wraps_and_no_segment_is_narrower_or_shorter_than_24() {
    // 16 segments on one line of 288 would each be under 18 wide. One letter each, so the label alone would make a segment about 23
    // wide: the floor is what holds it at 24.
    let ids: Vec<String> = ('a'..='p').map(String::from).collect();
    let labels: Vec<(&str, &str)> = ids.iter().map(|i| (i.as_str(), i.as_str())).collect();
    let rt = row_of(&labels, "a", true, 288.0);
    let mut lines = std::collections::BTreeSet::new();
    for id in &ids {
        let [x, y, w, h] = rect_of(&rt, id);
        assert!(
            w >= size::CONTROL_SM && h >= size::CONTROL_SM,
            "{id}: {w} x {h}"
        );
        assert!(x + w <= 288.0 + 0.5, "{id} is inside the line: {x} {w}");
        lines.insert((y * 10.0) as i32);
    }
    assert!(lines.len() > 1, "the row wrapped: {lines:?}");
    // The same sixteen without `wrapping` stay on one line and are narrower than a hit area: the form is why the control has it.
    let rt = row_of(&labels, "a", false, 288.0);
    assert!(rect_of(&rt, "p")[2] < size::CONTROL_SM);
}

#[test]
fn a_label_of_256_characters_makes_no_segment_wider_than_the_line_in_either_form() {
    let long = "w".repeat(256);
    for wrapping in [false, true] {
        let rt = row_of(
            &[("a", "A"), ("b", &long), ("c", "C")],
            "a",
            wrapping,
            288.0,
        );
        for id in ["a", "b", "c"] {
            let [x, _, w, h] = rect_of(&rt, id);
            assert!(
                x + w <= 288.0 + 0.5,
                "wrapping {wrapping}, {id}: {w} wide from {x}"
            );
            assert!(h >= size::CONTROL_SM, "wrapping {wrapping}, {id}: {h} high");
            // The words are inside their segment: a label that is not cut is as wide as its text and is drawn over the others.
            let [tx, _, tw, _] = text_rect(&rt, id);
            assert!(
                tx >= x - 0.5 && tx + tw <= x + w + 0.5,
                "wrapping {wrapping}, {id}: the text {tx} {tw} is in the segment {x} {w}"
            );
            if wrapping {
                assert!(w >= size::CONTROL_SM, "{id}: {w} wide");
                if id == "b" {
                    // The cut label is as wide as the segment allows: a step of space is left at each end.
                    let step = meldframe_ui_rune::bound::space::S2;
                    assert!(tw <= w - 2.0 * step + 0.5, "{tw} in {w}");
                    assert!(tx >= x + step - 0.5, "{tx} from {x}");
                }
            }
        }
    }
}

#[test]
fn a_segment_keeps_its_key_and_its_choice_when_another_is_added_before_it() {
    let before = row_of(&[("b", "B"), ("c", "C")], "c", true, 288.0);
    let after = row_of(&[("a", "A"), ("b", "B"), ("c", "C")], "c", true, 288.0);
    let (b, a) = (element(&before, "modes-c"), element(&after, "modes-c"));
    assert_eq!(a.key, b.key);
    assert_eq!(a.fill.hex(), b.fill.hex(), "c is chosen in both");
    assert_ne!(element(&after, "modes-a").fill.hex(), a.fill.hex());
}
