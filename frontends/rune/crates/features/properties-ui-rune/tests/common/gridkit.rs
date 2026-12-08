//! What the grid tests share: the node the panel shows, the undo steps, the actions as JSON and the refusals of the app layer.

use super::Rt;
use meldframe_app::Event;
use serde_json::{Value, json};

pub fn props(rt: &Rt) -> meldframe_app::Properties {
    rt.state.app.state().properties.clone().unwrap()
}

pub fn steps(rt: &Rt) -> usize {
    rt.state.app.state().history.undo_steps
}

pub fn set(id: &str, property: Value) -> Value {
    json!({"type": "setProperty", "id": id, "property": property})
}

pub fn typed(id: &str, field: Value, text: &str) -> Value {
    json!({"type": "typed", "entry": {"type": "property", "id": id, "field": field, "text": text}})
}

pub fn refusals(rt: &mut Rt) -> Vec<String> {
    rt.state
        .app
        .take_events()
        .into_iter()
        .filter_map(|e| match e {
            Event::Refused { code } => Some(code),
            _ => None,
        })
        .collect()
}
