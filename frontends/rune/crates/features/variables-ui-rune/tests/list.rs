//! The list of the Variables panel on the data of the real app layer, with no window: the rows by type with their swatches and uses, the
//! value fields and what they send, what the cap of the app layer leaves out, and the keys that name a row by its id.

mod common;

use common::*;
use meldframe_app::Action;
use meldframe_ui_rune::bound::{Colour, Theme};
use serde_json::json;
use variables_ui_rune::keys;

/// A colour of a file written with the given hex digits (the source holds no colour literal, U4).
fn h(digits: &str) -> String {
    format!("#{digits}")
}

#[test]
fn the_list_has_a_heading_for_each_type_and_a_row_for_each_variable_with_its_swatch_and_use() {
    let rt = window(Theme::Dark);
    assert_eq!(text(&rt, "var-count").as_deref(), Some("6 of 6"));
    // Two collections: each is a group of its name with a title; the first lists colours then numbers.
    assert_eq!(
        a11y(&rt, &keys::collection("collection", "c1"))["name"],
        "appearance"
    );
    assert_eq!(
        a11y(&rt, &keys::collection("collection", "c2"))["name"],
        "spacing"
    );
    assert_eq!(a11y(&rt, &keys::heading("c1", "color"))["name"], "Color 3");
    assert_eq!(
        a11y(&rt, &keys::heading("c1", "number"))["name"],
        "Number 2"
    );
    assert_eq!(
        a11y(&rt, &keys::heading("c2", "number"))["name"],
        "Number 1"
    );
    for id in ["bg", "ink", "accent", "round", "fade", "gap"] {
        assert_eq!(
            text(&rt, &keys::variable("var-name", id)).as_deref(),
            Some(id)
        );
        assert_eq!(a11y(&rt, &keys::variable("var", id))["name"], id);
    }
    // `ink` is an alias of `bg` in the dark mode, so `bg` is used once and `accent` not at all.
    assert_eq!(
        a11y(&rt, &keys::variable("var", "bg"))["description"],
        "used 1"
    );
    assert_eq!(
        a11y(&rt, &keys::variable("var", "accent"))["description"],
        "unused"
    );
    // The first mode is on: bg shows its light colour in its swatch and in its field.
    let light = hex(Theme::Light, Colour::Surface);
    assert_eq!(shown(&rt, &keys::value("bg", "light")), light);
    let bg = must(&rt, &keys::variable("var", "bg"));
    let swatch = rt
        .elements()
        .into_iter()
        .find(|e| {
            e.key.as_deref() == Some("swatch") && e.path.starts_with(&format!("{}/", bg.path))
        })
        .expect("a colour has a swatch");
    assert_eq!(&swatch.fill.hex()[..7], light);
    // A number has no swatch.
    let round = must(&rt, &keys::variable("var", "round"));
    assert!(
        !rt.elements().iter().any(
            |e| e.key.as_deref().is_some_and(|k| k.starts_with("swatch"))
                && e.path.starts_with(&format!("{}/", round.path))
        ),
        "a number draws no swatch"
    );
    assert_eq!(shown(&rt, &keys::value("round", "light")), "4");
}

#[test]
fn a_value_is_sent_as_typed_on_return_and_the_app_layer_decides_what_it_comes_to() {
    let mut rt = window(Theme::Dark);
    let field = keys::value("bg", "light");
    let blue = hex(Theme::Light, Colour::Accent);
    enter(&mut rt, &field, &blue);
    press_key(&mut rt, rune::Key::Enter);
    assert_eq!(
        sent_json(&rt),
        [
            json!({"type": "typed", "entry": {"type": "variableValue", "variable": "bg", "mode": "light", "text": blue}})
        ]
    );
    assert_eq!(shown(&rt, &field), blue, "the app layer took it");
    // The same value again sends nothing, and an untouched field sends nothing.
    press_key(&mut rt, rune::Key::Enter);
    assert_eq!(rt.state.sent.len(), 1);
    // One the app layer refuses puts the old text back.
    enter(&mut rt, &field, "not a colour");
    press_key(&mut rt, rune::Key::Enter);
    assert_eq!(rt.state.sent.len(), 2, "it was sent as typed");
    assert_eq!(
        shown(&rt, &field),
        blue,
        "and refused, so the field shows what the app layer has"
    );
    assert!(
        rt.state
            .events
            .iter()
            .any(|e| matches!(e, meldframe_app::Event::Refused { .. })),
        "{:?}",
        rt.state.events
    );
}

#[test]
fn escape_puts_the_value_back_and_sends_nothing() {
    let mut rt = window(Theme::Dark);
    let field = keys::value("round", "light");
    enter(&mut rt, &field, "99");
    assert_eq!(shown(&rt, &field), "99");
    press_key(&mut rt, rune::Key::Escape);
    assert_eq!(shown(&rt, &field), "4");
    assert!(rt.state.sent.is_empty());
}

#[test]
fn a_value_that_another_actor_changed_shows_in_its_field() {
    let mut rt = window(Theme::Dark);
    let field = keys::value("round", "light");
    assert_eq!(shown(&rt, &field), "4");
    act(
        &mut rt,
        meldframe_app::Action::SetVariableValue {
            variable: "round".into(),
            mode: "light".into(),
            value: meldframe_app::VariableValue::Literal { text: "6".into() },
        },
    );
    assert_eq!(shown(&rt, &field), "6");
}

#[test]
fn a_draft_that_was_not_committed_goes_with_the_field_when_the_mode_changes() {
    let mut rt = window(Theme::Dark);
    let field = keys::value("round", "light");
    enter(&mut rt, &field, "9");
    // Another actor (not a press, so the field is not left) puts the collection on the dark mode: the light field is gone.
    act(
        &mut rt,
        meldframe_app::Action::SetMode {
            collection: "c1".into(),
            mode: Some("dark".into()),
        },
    );
    assert!(element(&rt, &field).is_none());
    act(
        &mut rt,
        meldframe_app::Action::SetMode {
            collection: "c1".into(),
            mode: Some("light".into()),
        },
    );
    assert_eq!(
        shown(&rt, &field),
        "4",
        "what was typed and not committed did not come back"
    );
}

fn many(n: usize) -> Rt {
    use meldframe_ui_rune::bound::Theme;
    let mut commands = vec![
        serde_json::from_value(
            json!({"type": "addCollection", "collection": {"id": "c1", "name": "appearance",
            "modes": [{"id": "light", "name": "Light"}]}}),
        )
        .expect("a command"),
    ];
    for i in 0..n {
        commands.push(
            serde_json::from_value(json!({"type": "addVariable", "variable": {"id": format!("v{i:03}"), "collection": "c1",
                "name": format!("v{i:03}"), "type": "number", "values": {"light": i}}}))
            .expect("a command"),
        );
    }
    window_with(nodes(FILE), commands, &[], Theme::Dark)
}

#[test]
fn a_list_cut_at_the_cap_of_the_app_layer_says_how_much_is_drawn_and_how_much_is_left() {
    let rt = many(203);
    let p = &rt.state.app.state().variables;
    let listed: usize = p.collections.iter().map(|c| c.variables.len()).sum();
    assert_eq!((listed, p.matched, p.total), (200, 203, 203));
    assert_eq!(text(&rt, "var-count").as_deref(), Some("203 of 203"));
    assert_eq!(
        text(&rt, "var-truncated").as_deref(),
        Some("Showing 200 of 203. Narrow the search to see the rest.")
    );
    assert_eq!(
        text(&rt, &keys::collection("var-more", "c1")).as_deref(),
        Some("3 more in appearance")
    );
    assert!(
        element(&rt, &keys::variable("var", "v199")).is_some()
            && element(&rt, &keys::variable("var", "v200")).is_none()
    );
    // The list is the height of the table's `variables-list` and scrolls; one that fits is as high as its rows.
    let height = |rt: &Rt| must(rt, "var-list").rect[3];
    assert_eq!(height(&rt), meldframe_ui_rune::bound::size::VARIABLES_LIST);
    // Within the cap there is neither line.
    let rt = many(5);
    assert!(height(&rt) < meldframe_ui_rune::bound::size::VARIABLES_LIST);
    assert!(
        element(&rt, "var-truncated").is_none()
            && element(&rt, &keys::collection("var-more", "c1")).is_none()
    );
}

fn swatches_of(rt: &Rt, id: &str) -> usize {
    let row = must(rt, &keys::variable("var", id)).path;
    rt.elements()
        .iter()
        .filter(|e| {
            e.key.as_deref().is_some_and(|k| k.starts_with("swatch"))
                && e.path.starts_with(&format!("{row}/"))
        })
        .count()
}

#[test]
fn a_colour_has_a_swatch_in_each_form_the_file_holds_it_in() {
    let mut commands = variables();
    for (id, value) in [
        ("short", h("abc")),
        ("alpha", h("aabbcc80")),
        ("shorta", h("abcd")),
    ] {
        commands.push(
            serde_json::from_value(
                json!({"type": "addVariable", "variable": {"id": id, "collection": "c2", "name": id,
                "type": "color", "values": {"m1": value}}}),
            )
            .expect("a command"),
        );
    }
    let rt = window_with(nodes(FILE), commands, &[], Theme::Dark);
    for id in ["short", "alpha", "shorta"] {
        assert_eq!(
            swatches_of(&rt, id),
            1,
            "{id}: the file takes this colour, so the swatch draws it"
        );
    }
}

/// Draw `panel` in place of what the app layer says.
fn drawn(panel: meldframe_app::VariablesPanel) -> Rt {
    let mut rt = window(Theme::Dark);
    rt.update(|s, _| s.panel_override = Some(panel));
    settle(&mut rt);
    rt
}

#[test]
fn a_colour_that_resolves_to_nothing_or_to_text_that_is_no_colour_has_no_swatch() {
    let mut panel = window(Theme::Dark).state.app.state().variables.clone();
    assert_eq!(panel.collections[0].variables[0].id, "bg");
    for resolved in ["", "red", "not a colour"] {
        panel.collections[0].variables[0].values[0].resolved = resolved.to_owned();
        let rt = drawn(panel.clone());
        assert_eq!(swatches_of(&rt, "bg"), 0, "{resolved:?}");
    }
    let rt = drawn(window(Theme::Dark).state.app.state().variables.clone());
    assert_eq!(swatches_of(&rt, "bg"), 1);
}

#[test]
fn the_title_of_a_collection_is_drawn_when_there_are_several_and_not_when_there_is_one() {
    let rt = window(Theme::Dark);
    let title = |rt: &Rt, id: &str| {
        let group = must(rt, &keys::collection("collection", id)).path;
        rt.elements().into_iter().any(|e| {
            e.key.as_deref() == Some("title")
                && e.path.starts_with(&format!("{group}/"))
                && e.role == "heading"
        })
    };
    assert!(title(&rt, "c1") && title(&rt, "c2"));
    let one = window_with(
        nodes(FILE),
        variables().into_iter().take(6).collect(),
        &[],
        Theme::Dark,
    );
    assert!(element(&one, &keys::collection("collection", "c1")).is_some());
    assert!(!title(&one, "c1"), "one collection needs no title");
}

#[test]
fn the_list_follows_the_search_and_drops_a_collection_that_holds_no_match() {
    let mut rt = window(Theme::Dark);
    enter(&mut rt, "var-search", "round");
    assert!(element(&rt, &keys::variable("var", "round")).is_some());
    assert!(element(&rt, &keys::variable("var", "bg")).is_none());
    assert!(element(&rt, &keys::collection("collection", "c2")).is_none());
    enter(&mut rt, "var-search", "zzz");
    assert!(element(&rt, "var-list").is_some());
    assert!(element(&rt, &keys::collection("collection", "c1")).is_none());
}

fn add_colour_above_the_numbers(rt: &mut Rt, id: &str) {
    let hex = hex(Theme::Dark, Colour::Accent);
    let command = serde_json::from_value(json!({"type": "addVariable", "variable": {
        "id": id, "collection": "c1", "name": id, "type": "color",
        "values": {"light": hex, "dark": hex}}}))
    .expect("a command");
    act(
        rt,
        Action::EditVariables {
            commands: vec![command],
        },
    );
}

fn rows(rt: &Rt) -> Vec<String> {
    rt.elements()
        .into_iter()
        .filter_map(|e| e.key)
        .filter(|k| k.starts_with("var@"))
        .collect()
}

#[test]
fn a_row_added_above_the_one_being_edited_leaves_the_focus_and_the_text_on_it() {
    let mut rt = window(Theme::Dark);
    let field = keys::value("round", "light");
    enter(&mut rt, &field, "9");
    let before = rows(&rt);
    // Colours are listed before numbers, so the new colour comes above `round` and moves it down a row.
    add_colour_above_the_numbers(&mut rt, "extra");
    let after = rows(&rt);
    assert_ne!(before, after, "the list changed");
    let position = |rows: &[String], id: &str| {
        rows.iter()
            .position(|k| *k == keys::variable("var", id))
            .unwrap()
    };
    assert!(
        position(&after, "round") > position(&before, "round"),
        "round moved down: {before:?} then {after:?}"
    );
    let now = focused(&rt).expect("the focus is still somewhere");
    assert!(
        now.path.contains(&format!("/{field}/")),
        "the focus is on the same field: {}",
        now.path
    );
    assert_eq!(
        shown(&rt, &field),
        "9",
        "and what was typed in it is still there"
    );
    assert!(
        rt.state.sent.len() == 1,
        "only the new variable was sent (by the test itself)"
    );
}

#[test]
fn the_name_of_a_variable_that_a_node_is_bound_to_is_drawn_in_the_chip_colour() {
    use meldframe_ui_rune::bound::{Colour, Theme, colour};
    let mut rt = window_with(nodes(FILE), variables(), &["r1"], Theme::Dark);
    let ink = |rt: &Rt, id: &str| {
        must(rt, &keys::variable("var-name", id))
            .text_color
            .expect("an ink")
    };
    assert_eq!(ink(&rt, "fade"), colour(Theme::Dark, Colour::TextSecondary));
    act(
        &mut rt,
        meldframe_app::Action::BindProperty {
            id: "r1".into(),
            field: meldframe_app::BindField::Opacity,
            variable: Some("fade".into()),
        },
    );
    assert_eq!(ink(&rt, "fade"), colour(Theme::Dark, Colour::ChipText));
    assert_eq!(
        ink(&rt, "round"),
        colour(Theme::Dark, Colour::TextSecondary)
    );
}

#[test]
fn an_alias_is_an_arrow_and_the_name_of_its_target_and_a_field_is_named_after_the_name_of_its_mode()
{
    let mut rt = window(Theme::Dark);
    act(
        &mut rt,
        Action::SetMode {
            collection: "c1".into(),
            mode: Some("dark".into()),
        },
    );
    assert_eq!(shown(&rt, &keys::value("ink", "dark")), "\u{2192} bg");
    assert_eq!(shown(&rt, &keys::value("round", "dark")), "12");
    // The name is the mode's name, not its id.
    assert_eq!(
        input(&rt, &keys::value("round", "dark")).label.as_deref(),
        Some("round in Dark")
    );
}

#[test]
fn a_mode_with_no_name_is_called_by_the_word_for_it_in_the_name_of_its_field() {
    let mut commands = variables();
    commands[0] = serde_json::from_value(
        json!({"type": "addCollection", "collection": {"id": "c1", "name": "appearance",
        "modes": [{"id": "light", "name": ""}, {"id": "dark", "name": "Dark"}]}}),
    )
    .expect("a command");
    let rt = window_with(nodes(FILE), commands, &[], Theme::Dark);
    assert_eq!(
        input(&rt, &keys::value("round", "light")).label.as_deref(),
        Some("round in (no name)")
    );
}
