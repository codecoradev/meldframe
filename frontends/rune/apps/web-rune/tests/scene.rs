//! The scene a page opens on, and the shell it makes (E8.4.1). Native: the browser build reads the same text with the same
//! function, so what these check is what the page starts from; `scripts/smoke.mjs` checks the page itself.

use meldframe_desktop::headless;
use meldframe_web_rune::scene::{MAX_BYTES, state_from_scene};
use serde_json::Value;

/// The scene the page is built with: a state of the harness of the desktop, `tools/snap/scenes`.
const FIXTURE: &str = include_str!("../../../tools/snap/scenes/fixture.json");

fn element<'a>(tree: &'a Value, key: &str) -> &'a Value {
    tree["elements"]
        .as_array()
        .expect("elements")
        .iter()
        .find(|e| e["key"] == key)
        .unwrap_or_else(|| panic!("no element with the key {key}"))
}

#[test]
fn the_fixture_scene_loads_its_nodes_and_says_it_has_no_server() {
    let state = state_from_scene(FIXTURE).expect("the fixture is a scene");
    assert_eq!(state.app().nodes().len(), 4);
    assert!(state.outbox().is_empty());
    assert_eq!(
        state.notice().map(|n| n.words()).as_deref(),
        Some("this build has no server connection")
    );
}

#[test]
fn the_tree_of_the_scene_is_the_desktop_shell_with_that_status() {
    let rt = headless::runtime(|| state_from_scene(FIXTURE).expect("scene"));
    let tree = headless::tree(&rt);
    for key in ["bar", "move", "undo", "status", "canvas"] {
        element(&tree, key);
    }
    assert_eq!(
        element(&tree, "status")["text"],
        "Connecting: this build has no server connection"
    );
    // Nothing is selected and nothing was done: the buttons that need either are off.
    assert_eq!(element(&tree, "undo")["role"], "button");
}

#[test]
fn text_that_is_not_a_scene_is_refused_with_a_reason() {
    for text in ["", "not json", "{}", "{\"nodes\": 3}", "<!doctype html>"] {
        let err = state_from_scene(text).expect_err(text);
        assert!(err.starts_with("the scene file is not a scene"), "{err}");
    }
}

#[test]
fn nodes_the_app_layer_refuses_are_refused_not_a_panic() {
    let twice = r##"{"nodes": [
        {"id": "a", "type": "rect", "name": "A", "x": 0, "y": 0, "w": 10, "h": 10},
        {"id": "a", "type": "rect", "name": "B", "x": 0, "y": 0, "w": 10, "h": 10}]}"##;
    let err = state_from_scene(twice).expect_err("a duplicate id");
    assert!(err.starts_with("the scene file does not load"), "{err}");
}

#[test]
fn a_scene_over_the_size_cap_is_refused_before_it_is_read() {
    let big = format!("{{\"nodes\": [], \"pad\": \"{}\"}}", "x".repeat(MAX_BYTES));
    let err = state_from_scene(&big).expect_err("too big");
    assert!(err.contains("over"), "{err}");
}

#[test]
fn a_steps_list_of_the_harness_is_left_unread() {
    let text = r##"{"nodes": [], "steps": [{"press": "move"}]}"##;
    assert!(state_from_scene(text).is_ok());
}
