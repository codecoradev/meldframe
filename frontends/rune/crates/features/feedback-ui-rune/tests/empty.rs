//! The empty state of a file with no frame, over the real app layer: when it shows, what its button asks for, and that the canvas under
//! it still takes the pointer; and its goldens and its glossary scan.

mod common;

use common::live::*;
use common::*;
use feedback_ui_rune::empty::{self, ADD, TEXT, TITLE, can_add, has_frames};
use feedback_ui_rune::{Out, keys};
use meldframe_app::{Action, App};
use meldframe_app_model::Connection;
use meldframe_ui_rune::bound::Theme;
use meldframe_ui_rune::gallery::glossary::assert_none_avoided;
use meldframe_ui_rune::gallery::words::visible_words;
use rune::Pick;

#[test]
fn a_file_with_no_frame_gets_the_empty_state_even_with_loose_shapes_and_text() {
    assert!(!has_frames(&loose()));
    assert!(has_frames(&with_frame()));
    assert!(!has_frames(&[]));
    let rt = live(Theme::Dark, loose());
    assert!(element(&rt, keys::EMPTY).is_some());
    assert_eq!(text(&rt, "title").as_deref(), Some(TITLE));
    assert_eq!(text(&rt, "text").as_deref(), Some(TEXT));
    let rt = live(Theme::Dark, with_frame());
    assert!(element(&rt, keys::EMPTY).is_none(), "a frame is there");
}

#[test]
fn a_canvas_that_is_not_ready_has_nothing_to_say_yet() {
    let mut rt = live(Theme::Dark, loose());
    update(&mut rt, |s| s.ready = false);
    assert!(element(&rt, keys::EMPTY).is_none());
    update(&mut rt, |s| s.ready = true);
    assert!(element(&rt, keys::EMPTY).is_some());
}

#[test]
fn the_state_follows_the_file_as_a_frame_is_made_and_removed() {
    let mut rt = live(Theme::Dark, vec![]);
    assert!(element(&rt, keys::EMPTY).is_some(), "an empty file");
    tell(
        &mut rt,
        Action::CreatePreset {
            preset: meldframe_app::FramePreset::Desktop,
            x: 0.0,
            y: 0.0,
            parent: None,
        },
    );
    assert!(element(&rt, keys::EMPTY).is_none(), "the first frame");
    let id = rt.state.app.nodes()[0].id.clone();
    tell(&mut rt, Action::Delete { ids: vec![id] });
    assert!(element(&rt, keys::EMPTY).is_some(), "and gone again");
}

#[test]
fn the_button_asks_the_host_for_a_frame_when_the_connection_is_live() {
    let mut rt = live(Theme::Dark, loose());
    let add = element(&rt, keys::ADD_FRAME).expect("the button");
    assert!(add.focusable);
    press(&mut rt, keys::ADD_FRAME);
    assert_eq!(rt.state.sent, [Out::AddFrame]);
    assert_eq!(ADD, "Add a frame");
}

#[test]
fn a_file_that_has_not_loaded_says_nothing_about_its_frames() {
    // `App::new` starts `Connecting`: the nodes are the ones the window was made with, and the file may still be on its way.
    let app = App::new(OWN, "test", 1, loose(), 0).expect("the file loads");
    assert_eq!(app.state().connection, Connection::Connecting);
    let rt = window(Theme::Dark, app);
    assert!(element(&rt, keys::EMPTY).is_none(), "still loading");
    assert!(!empty::shown(true, &loose(), &Connection::Connecting));
    assert!(empty::shown(true, &loose(), &Connection::Live));
}

#[test]
fn the_state_is_drawn_in_every_connection_after_the_load_and_the_button_only_when_live() {
    let cases = [
        ("live", app_over(loose()), true),
        ("offline", offline(loose(), 0), false),
        ("reconnecting", reconnecting(loose(), 0), false),
        ("halted", diverged(loose()), false),
    ];
    for (name, app, on) in cases {
        let connection = app.state().connection;
        assert_eq!(can_add(&connection), on, "{name}: the predicate");
        let mut rt = window(Theme::Dark, app);
        let add = element(&rt, keys::ADD_FRAME).unwrap_or_else(|| panic!("{name}: the state"));
        assert_eq!(add.focusable, on, "{name}: the button");
        press(&mut rt, keys::ADD_FRAME);
        assert_eq!(rt.state.sent.len(), usize::from(on), "{name}: a press");
    }
}

#[test]
fn the_container_takes_no_pointer_so_a_drag_with_the_frame_tool_starts_anywhere() {
    let rt = live(Theme::Light, loose());
    let pick = Pick::new().interactive(true);
    for (x, y) in [(5.0, 5.0), (640.0, 40.0), (1270.0, 795.0), (300.0, 400.0)] {
        assert!(
            rt.element_at_with(x, y, pick).is_none(),
            "something takes the pointer at {x},{y}"
        );
    }
    let [x, y, w, h] = rect(&rt, keys::ADD_FRAME);
    assert!(
        rt.element_at_with(x + w / 2.0, y + h / 2.0, pick).is_some(),
        "the button does"
    );
}

#[test]
fn the_card_is_named_by_its_title_and_the_title_is_a_heading() {
    let rt = live(Theme::Dark, loose());
    let card = element(&rt, keys::EMPTY).expect("the card");
    assert_eq!((card.role, card.label.as_deref()), ("region", Some(TITLE)));
    assert_eq!(element(&rt, "title").expect("the title").role, "heading");
}

#[test]
fn each_state_in_both_themes_is_its_golden_and_the_same_bytes_twice() {
    for _ in 0..2 {
        for theme in Theme::ALL {
            for (name, rt) in empty_states(theme) {
                golden(&name, &rt);
            }
        }
    }
}

#[test]
fn no_text_of_any_state_with_a_golden_is_a_term_the_glossary_avoids() {
    for (name, rt) in empty_states(Theme::Dark) {
        let words = visible_words(&rt);
        assert!(
            name.ends_with("not-ready.dark") == words.is_empty(),
            "{name}: {words:?}"
        );
        assert_none_avoided(words.iter().map(String::as_str), &[]);
    }
}
