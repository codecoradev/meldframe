//! Names, roles and hit areas from the trees (E8.3.4, `E8.3.3`'s second box for this panel): every control of every scene has a name
//! and a role in the accessibility tree and a hit area of 24 points or more, a section is a named group with a heading, a radio
//! group is named and its segments are numbered, and a note is a note.

mod common;

use common::*;
use meldframe_ui_rune::bound::{Theme, size};
use rune::ElementInfo;
use serde_json::Value;

const SCENES: [(&str, bool); 6] = [
    ("r1", false),
    ("row", false),
    ("even", false),
    ("kid", true),
    ("kid", false),
    ("t1", false),
];

/// The element that is pressed for `e`: the box of a field (the editor is only the text inside it), the control itself otherwise.
fn hit(rt: &Rt, e: &ElementInfo) -> [f32; 4] {
    if e.key.as_deref() == Some("input") {
        let path = e
            .path
            .strip_suffix("/value/input")
            .expect("an editor in a box");
        return rt
            .elements()
            .into_iter()
            .find(|b| b.path == path)
            .expect("the box")
            .rect;
    }
    e.rect
}

#[test]
fn every_focusable_control_has_a_name_a_role_and_a_hit_area_of_24_or_more() {
    for theme in Theme::ALL {
        for (select, laid) in SCENES {
            let file = nodes(FILE);
            let rt = if laid {
                window_laid(file, &[select], theme)
            } else {
                window(file, &[select], theme)
            };
            let focusable: Vec<_> = rt.elements().into_iter().filter(|e| e.focusable).collect();
            assert!(focusable.len() >= 6, "{select}: the panel has controls");
            for e in focusable {
                let what = format!("{select} {laid} {} {:?}", theme.name(), e.key);
                assert!(!e.role.is_empty() && e.role != "group", "{what}: a role");
                assert!(
                    e.label.as_deref().is_some_and(|l| !l.trim().is_empty()),
                    "{what}: a name"
                );
                let [_, _, w, h] = hit(&rt, &e);
                assert!(
                    w >= size::CONTROL_SM && h >= size::CONTROL_SM,
                    "{what}: {w} x {h}"
                );
            }
        }
    }
}

#[test]
fn a_section_is_a_named_group_with_a_heading_and_a_radio_group_is_named_and_numbered() {
    let rt = window(nodes(FILE), &["row"], Theme::Dark);
    for (key, title) in [
        ("section-position", "Position"),
        ("section-size", "Size"),
        ("section-layout", "Layout"),
        ("section-appearance", "Appearance"),
        ("section-fill", "Fill"),
        ("section-border", "Border"),
        ("section-shadow", "Shadow"),
    ] {
        let s = must(&rt, key);
        assert_eq!((s.role, s.label.as_deref()), ("group", Some(title)));
    }
    let titles: Vec<_> = rt
        .elements()
        .into_iter()
        .filter(|e| e.role == "heading")
        .filter_map(|e| e.text)
        .collect();
    assert_eq!(
        titles,
        [
            "Position",
            "Size",
            "Layout",
            "Appearance",
            "Fill",
            "Border",
            "Shadow"
        ]
    );
    for (group, n) in [("prop-sw", 3), ("prop-layout", 4), ("prop-justify", 4)] {
        let g = a11y(&rt, group);
        assert_eq!(g["role"], "radio-group", "{group}");
        assert!(
            g["name"].as_str().is_some_and(|n| !n.is_empty()),
            "{group}: a name"
        );
        let radios: Vec<&Value> = g["children"]
            .as_array()
            .unwrap()
            .iter()
            .filter(|c| c["role"] == "radio-button")
            .collect();
        assert_eq!(radios.len(), n);
        for (i, r) in radios.iter().enumerate() {
            assert_eq!(r["position"], i + 1, "{group}: position in the set");
        }
    }
}

#[test]
fn the_names_are_the_labels_the_web_copy_gives_its_fields() {
    let rt = window(nodes(FILE), &["row"], Theme::Light);
    let name = |f: &str| input(&rt, f).label.unwrap();
    for (field, label) in [
        ("name", "Name"),
        ("x", "X"),
        ("y", "Y"),
        ("w", "Width"),
        ("h", "Height"),
        ("gap", "Gap"),
        ("padding", "Padding, all sides"),
        ("padding-top", "Padding top"),
        ("padding-left", "Padding left"),
    ] {
        assert_eq!(name(field), label);
    }
}

#[test]
fn a_note_is_a_note_and_the_locked_position_is_explained_to_a_reader() {
    let rt = window_laid(nodes(FILE), &["kid"], Theme::Dark);
    let notes: Vec<_> = rt
        .elements()
        .into_iter()
        .filter(|e| e.role == "note")
        .collect();
    assert_eq!(notes.len(), 1, "the hug on a rectangle");
    assert!(
        notes[0]
            .text
            .as_deref()
            .unwrap()
            .starts_with("Hug width only applies")
    );
    let position = must(&rt, "section-position");
    assert_eq!(
        position.description.as_deref(),
        Some("Set by the auto layout of the parent.")
    );
    assert!(must(&rt, "prop-position-note").text.is_some());
}

#[test]
fn the_mini_remove_buttons_of_the_border_and_of_a_gradient_stop_are_named_and_reach_the_hit_area() {
    use meldframe_app::{FillKind, Property};
    for theme in Theme::ALL {
        let border = window_styled("r1", theme);
        let stops = window_set(
            "r1",
            theme,
            vec![
                Property::FillType(FillKind::Linear),
                Property::AddGradientStop {},
            ],
        );
        for (rt, key, name) in [
            (&border, "prop-border-remove", "Remove border"),
            (&stops, "prop-gradient-0-remove", "Remove stop 1"),
            (&stops, "prop-gradient-2-remove", "Remove stop 3"),
        ] {
            let e = must(rt, key);
            let what = format!("{key} {}", theme.name());
            assert_eq!(e.label.as_deref(), Some(name), "{what}");
            assert!(e.focusable && !e.inert, "{what}: enabled");
            assert_eq!(e.role, "button", "{what}");
            assert!(
                e.rect[2] >= size::CONTROL_SM && e.rect[3] >= size::CONTROL_SM,
                "{what}: {:?}",
                e.rect
            );
        }
    }
}
