//! The controls of the kit, headless (E8.3.1): an element tree golden of every state of every control in both themes, the same
//! dump `meldframe-snap --kit` writes, the properties every control has in every state (a name, a role, a hit area of 24
//! points or more, the dimming of a disabled one) and the live states the runtime drives (hover, press, keyboard focus).
//!
//! `MELDFRAME_UPDATE_GOLDEN=1` writes the goldens; the change is then read in the diff.

use meldframe_ui_rune::bound::{self, Colour, Theme, size};
use meldframe_ui_rune::gallery::{Gallery, Kind, Six, dump, runtime};
use rune::Runtime;
use serde_json::{Value, json};
use std::path::PathBuf;

fn render(kind: Kind, six: Six, theme: Theme) -> Runtime<Gallery> {
    runtime(Gallery::new(kind, six, theme))
}

fn text(value: &Value) -> String {
    let mut text = serde_json::to_string_pretty(value).expect("json");
    text.push('\n');
    text
}

/// Every state of the control in both themes as one dump: `{theme: {state: dump}}`.
fn matrix(kind: Kind) -> Value {
    let mut themes = serde_json::Map::new();
    for theme in Theme::ALL {
        let mut states = serde_json::Map::new();
        for six in kind.states() {
            states.insert(six.name().to_owned(), dump(&render(kind, *six, theme)));
        }
        themes.insert(theme.name().to_owned(), Value::Object(states));
    }
    json!({ "control": kind.name(), "themes": themes })
}

fn golden(name: &str, bytes: &str) {
    let file = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("tests/golden/kit")
        .join(name);
    if std::env::var_os("MELDFRAME_UPDATE_GOLDEN").is_some() {
        std::fs::write(&file, bytes).expect("the golden is written");
        return;
    }
    let want = std::fs::read_to_string(&file).unwrap_or_else(|e| {
        panic!(
            "{}: {e}; MELDFRAME_UPDATE_GOLDEN=1 writes it",
            file.display()
        )
    });
    assert!(
        want == bytes,
        "{name} differs from its golden; MELDFRAME_UPDATE_GOLDEN=1 writes it, and the diff says what changed"
    );
}

#[test]
fn every_state_of_every_control_is_a_golden_that_is_stable_across_two_runs() {
    for kind in Kind::ALL {
        let (first, second) = (text(&matrix(kind)), text(&matrix(kind)));
        assert!(
            first == second,
            "{}: two runs give the same bytes",
            kind.name()
        );
        golden(&format!("{}.json", kind.name()), &first);
    }
}

fn element<'a>(dump: &'a Value, key: &str) -> &'a Value {
    dump["elements"]
        .as_array()
        .expect("elements")
        .iter()
        .find(|e| e["key"] == key)
        .unwrap_or_else(|| panic!("no element {key}"))
}

/// The element a control is pressed on, which is its hit area: the control itself, the box that routes a press to the editor in a
/// field, the second tab of a tab list (the one a scene puts in a state), the first button of a pair that has a tooltip.
fn pressable(kind: Kind, dump: &Value) -> &Value {
    let key = match kind {
        Kind::Field | Kind::FieldError | Kind::TextArea => "box",
        Kind::Segmented => "scale-2",
        Kind::Tabs => "tab-activity",
        Kind::Tooltip => "first",
        Kind::Menu => "duplicate",
        Kind::Popover => "copy",
        Kind::Dialog => "delete",
        _ => "subject",
    };
    element(dump, key)
}

/// The element that carries the name of a control (and takes its focus): the control itself, or for a field its editor.
fn named(kind: Kind, dump: &Value) -> &Value {
    match kind {
        Kind::Field | Kind::FieldError | Kind::TextArea => element(dump, "input"),
        _ => pressable(kind, dump),
    }
}

#[test]
fn every_control_in_every_state_has_a_name_a_role_and_a_hit_area_of_24_or_more() {
    for kind in Kind::ALL {
        for theme in Theme::ALL {
            for six in kind.states() {
                let d = dump(&render(kind, *six, theme));
                let (hit, name) = (pressable(kind, &d), named(kind, &d));
                let what = format!("{} {} {}", kind.name(), theme.name(), six.name());
                assert!(
                    name["role"].as_str().is_some_and(|r| !r.is_empty()),
                    "{what}: a role"
                );
                let [_, _, w, h] = hit["rect"]
                    .as_array()
                    .expect("rect")
                    .iter()
                    .map(|v| v.as_f64().unwrap())
                    .collect::<Vec<_>>()[..]
                else {
                    panic!("{what}: a rect")
                };
                assert!(
                    w >= f64::from(size::CONTROL_SM) && h >= f64::from(size::CONTROL_SM),
                    "{what}: {w} x {h}"
                );
                assert!(
                    !name["label"].as_str().unwrap_or_default().trim().is_empty(),
                    "{what}: a name"
                );
                assert_eq!(
                    name["focusable"],
                    *six != Six::Disabled,
                    "{what}: a disabled control takes no focus"
                );
            }
        }
    }
}

#[test]
fn the_accessibility_tree_names_each_control_by_role_and_says_when_it_is_disabled_or_on() {
    for (kind, role, name) in [
        (Kind::Primary, "button", "Save"),
        (Kind::Toggle, "button", "Snap to grid"),
        (Kind::Icon, "button", "Search layers"),
        (Kind::Switch, "switch", "Clip content"),
        (Kind::Field, "text-input", "Width"),
    ] {
        let enabled = render(kind, Six::Default, Theme::Dark)
            .accessibility_json()
            .to_string();
        let off = render(kind, Six::Disabled, Theme::Dark)
            .accessibility_json()
            .to_string();
        for tree in [&enabled, &off] {
            assert!(
                tree.contains(role) && tree.contains(name),
                "{}: {role} {name} in {tree}",
                kind.name()
            );
        }
        assert_ne!(enabled, off, "{}: disabled shows in the tree", kind.name());
    }
    let on = render(Kind::Switch, Six::Selected, Theme::Dark)
        .accessibility_json()
        .to_string();
    assert_ne!(
        on,
        render(Kind::Switch, Six::Default, Theme::Dark)
            .accessibility_json()
            .to_string(),
        "on shows in the tree"
    );
}

#[test]
fn the_fills_of_a_button_are_the_roles_of_the_state_matrix_in_both_themes() {
    // The states of DESIGN.md 5.1: primary accent-strong, accent-hover, accent-pressed; secondary control, control-selected, field.
    for theme in Theme::ALL {
        for (kind, rest, hover, pressed) in [
            (
                Kind::Primary,
                Colour::AccentStrong,
                Colour::AccentHover,
                Colour::AccentPressed,
            ),
            (
                Kind::Destructive,
                Colour::DangerStrong,
                Colour::DangerHover,
                Colour::DangerPressed,
            ),
            (
                Kind::Secondary,
                Colour::Control,
                Colour::ControlSelected,
                Colour::Field,
            ),
        ] {
            for (six, role) in [
                (Six::Default, rest),
                (Six::Hover, hover),
                (Six::Pressed, pressed),
            ] {
                let d = dump(&render(kind, six, theme));
                let want = format!("{}ff", role.value(theme));
                assert_eq!(
                    pressable(kind, &d)["fill"],
                    want.as_str(),
                    "{} {} {}",
                    kind.name(),
                    theme.name(),
                    six.name()
                );
            }
        }
    }
}

#[test]
fn the_kit_hands_its_controls_the_selection_colour_for_the_ring() {
    // The width, the offset and what is drawn are Rune's (tests/pixels.rs reads them in the pixels); the colour is the kit's.
    for theme in Theme::ALL {
        assert_eq!(
            bound::kit(theme).c.border_focus.hex()[..7],
            *Colour::Selection.value(theme)
        );
    }
}

/// A label that is empty or only spaces (text that came from a file, U9) does not stop the view: the control takes the word for
/// what it is as its name, so it still has one in the accessibility tree.
#[test]
fn an_empty_label_never_stops_the_view_and_the_control_is_named_for_what_it_is() {
    use meldframe_ui_rune::controls::{Button, Field, IconButton, Switch};
    use rune::{Cx, El, Env, TextEdit};
    fn page(_: &(), _: &mut Cx<()>) -> El {
        let k = bound::kit(Theme::Dark);
        rune::col()
            .child(Button::new("b", " ").build(&k))
            .child(IconButton::new("i", "", k.glyph.close).build(&k))
            .child(Switch::new("s", "\t", false).build(&k))
            .child(Field::new("f", "", "", &TextEdit::new("")).build(&k))
    }
    let mut rt = Runtime::new((), page, (320.0, 240.0), Env::new(true, 1.0));
    rt.frame(0.0);
    let tree = rt.accessibility_json().to_string();
    for name in ["Button", "Icon button", "Switch", "Field"] {
        assert!(
            tree.contains(&format!("\"name\":\"{name}\"")),
            "{name} in {tree}"
        );
    }
}
