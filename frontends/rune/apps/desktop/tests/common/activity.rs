//! What the parity tests of the Activity tab share (E8.3.12): the window with the tab open and the scripted server answering, two
//! batches of an agent as the live socket brings them, and the readers of the panel's words.

use super::design::*;
use super::parity::node;
use super::server::Server;
use serde_json::{Value, json};

pub const AGENT: &str = "agent:scribe";
pub const T0: &str = "Design with agents";
pub const T1: &str = "Design faster";
pub const PERSON_FILL: &str = "#16a34a";
pub const NOTE_A: &str = "Builds the hero.";
pub const NOTE_B: &str = "Retitles it <b>bold</b>\nand moves it.";

pub fn add(node: Value) -> Value {
    json!({"type": "addNode", "node": node})
}

pub fn update(id: &str, patch: Value) -> Value {
    json!({"type": "updateNode", "id": id, "patch": patch})
}

/// The Activity tab open, the file empty of batches and the transport answering.
pub fn started() -> (Rt, Server) {
    let mut rt = window(&[]);
    open_activity(&mut rt);
    let mut server = Server::new();
    server.serve(&mut rt);
    (rt, server)
}

/// Batch 1 builds the hero with its heading and blurb, batch 2 retitles the heading, moves it and recolours the hero.
pub fn two_batches(rt: &mut Rt, server: &mut Server) {
    let hero = json!({"id": "hero", "type": "frame", "name": "Hero", "parentId": null, "x": 0, "y": 0, "w": 480, "h": 260, "fill": "#1d3b6e"});
    let text = |id: &str, name: &str, y: u32, text: &str| {
        add(
            json!({"id": id, "type": "text", "name": name, "parentId": "hero", "x": 32, "y": y, "w": 300, "h": 30, "text": text}),
        )
    };
    server.batch(
        rt,
        1,
        AGENT,
        "a",
        Some(NOTE_A),
        vec![
            add(hero),
            text("heading", "Heading", 32, T0),
            text("blurb", "Blurb", 90, "One canvas for people and agents."),
        ],
    );
    server.batch(
        rt,
        2,
        AGENT,
        "b",
        Some(NOTE_B),
        vec![
            update("heading", json!({"text": T1, "x": 80})),
            update("hero", json!({"fill": "#1e40af"})),
        ],
    );
}

pub fn field(rt: &Rt, id: &str, name: &str) -> Value {
    serde_json::to_value(node(rt, id).expect("the node")).expect("data")[name].clone()
}

pub fn tab_label(rt: &Rt) -> Option<String> {
    must(rt, "tab-activity").label
}

pub fn words(rt: &Rt, key: &str) -> Option<String> {
    must(rt, key).text
}

/// The first text inside the element keyed `key` (a pill holds its words in a child with no key of its own).
pub fn inner(rt: &Rt, key: &str) -> Option<String> {
    let root = must(rt, key).path;
    rt.elements()
        .into_iter()
        .find(|e| e.path.starts_with(&format!("{root}/")) && e.text.is_some())
        .and_then(|e| e.text)
}
