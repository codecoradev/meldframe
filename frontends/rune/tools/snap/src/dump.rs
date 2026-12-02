//! The dump: the element tree of the window and the state of the app layer after the steps, as one JSON document.

use meldframe_desktop::{State, headless};
use rune::Runtime;
use serde_json::{Value, json};

/// The name of the format, so a reader can tell one that changed.
pub const FORMAT: &str = "meldframe-snap/1";

/// The dump of the window `rt` for the state `name` after `steps` steps: the keys of `headless::tree` (`window`, `elements`),
/// and `format`, `state`, `steps` and `app`. `serde_json` writes the keys in sorted order, so the text is the same for the
/// same window.
pub fn dump(name: &str, steps: usize, window: (f32, f32), rt: &Runtime<State>) -> Value {
    let app = rt.state.app();
    let shown = app.state();
    let nodes: Vec<Value> = app
        .nodes()
        .iter()
        .map(|n| {
            json!({
                "id": n.id,
                "type": n.kind,
                "parentId": n.parent_id,
                "x": n.x, "y": n.y, "w": n.w, "h": n.h,
            })
        })
        .collect();
    let mut value = headless::tree_sized(rt, window);
    value["format"] = json!(FORMAT);
    value["state"] = json!(name);
    value["steps"] = json!(steps);
    value["app"] = json!({
        "selection": shown.selection,
        "tool": shown.tool,
        "panels": shown.panels,
        "rightTab": shown.right_tab,
        "camera": shown.camera,
        "viewport": shown.viewport,
        "pointer": shown.pointer,
        "connection": shown.connection,
        "history": {
            "canUndo": shown.history.can_undo,
            "canRedo": shown.history.can_redo,
            "undoSteps": shown.history.undo_steps,
        },
        "pending": shown.pending.len(),
        "outbox": rt.state.outbox().len(),
        "nodes": nodes,
    });
    value
}

/// The dump as pretty text with a closing newline.
pub fn text(value: &Value) -> String {
    let mut text = serde_json::to_string_pretty(value).expect("json");
    text.push('\n');
    text
}
