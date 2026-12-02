//! What the page's own events hand the shell (E8.4.2): an image that was uploaded fills the shape the person had selected, and a
//! refusal is words in the status line that go when the next image is taken. The app layer decides the fill; the shell passes it
//! on and says what happened.

use meldframe_app::Action;
use meldframe_desktop::{Incoming, State};
use meldframe_protocol::Node;

fn nodes() -> Vec<Node> {
    serde_json::from_str(
        r##"[{"id": "root", "type": "frame", "name": "Page", "x": 0, "y": 0, "w": 800, "h": 560, "fill": "#f4f4f5"},
             {"id": "r1", "type": "rect", "name": "Box", "parentId": "root", "x": 10, "y": 10, "w": 50, "h": 40, "fill": "#3366cc"}]"##,
    )
    .expect("the nodes parse")
}

fn state() -> State {
    State::with_nodes(nodes(), true)
}

fn image_of(state: &State, id: &str) -> Option<String> {
    let node = state.app().nodes().iter().find(|n| n.id == id)?;
    node.image.as_ref().map(|i| i.asset_id.clone())
}

#[test]
fn an_uploaded_image_fills_the_node_it_was_for_as_one_step_the_person_can_undo() {
    let mut state = state();
    let id = "a".repeat(64);
    assert!(state.receive(Incoming::Fill {
        node: "r1".into(),
        asset_id: id.clone()
    }));
    assert_eq!(image_of(&state, "r1"), Some(id));
    let fit = state
        .app()
        .nodes()
        .iter()
        .find(|n| n.id == "r1")
        .and_then(|n| n.image.as_ref())
        .map(|i| i.fit);
    assert_eq!(
        fit,
        Some(meldframe_protocol::ImageFit::Cover),
        "a node with no image gets the app layer's own fit, not one of the shell's"
    );
    state.act(Action::Undo {});
    assert_eq!(
        image_of(&state, "r1"),
        None,
        "one undo takes the whole fill back"
    );
}

#[test]
fn an_image_for_a_node_that_is_gone_or_with_an_id_that_is_not_one_changes_nothing() {
    let mut state = state();
    state.receive(Incoming::Fill {
        node: "gone".into(),
        asset_id: "a".repeat(64),
    });
    state.receive(Incoming::Fill {
        node: "r1".into(),
        asset_id: "not-an-id".into(),
    });
    assert_eq!(image_of(&state, "r1"), None);
}

#[test]
fn a_refusal_is_words_in_the_status_line_and_the_next_image_taken_clears_them() {
    let mut state = state();
    let before = state.status_words();
    assert!(state.receive(Incoming::Notice(
        "The image is too large: the most is 10 MiB.".into()
    )));
    assert_eq!(
        state.status_words(),
        format!("{before}: The image is too large: the most is 10 MiB.")
    );
    assert!(
        !state.receive(Incoming::Notice(
            "The image is too large: the most is 10 MiB.".into()
        )),
        "the same words again change nothing to draw"
    );
    state.receive(Incoming::Fill {
        node: "r1".into(),
        asset_id: "b".repeat(64),
    });
    assert_eq!(state.status_words(), before);
}

#[test]
fn the_words_are_made_safe_and_short_before_they_are_kept() {
    let mut state = state();
    state.receive(Incoming::Notice(format!(
        "a\u{202e}b\u{200b}c{}",
        "x".repeat(1000)
    )));
    let words = state.status_words();
    assert!(words.chars().count() < 400);
    assert!(!words.contains('\u{202e}') && !words.contains('\u{200b}'));
}
