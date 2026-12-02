//! The element tree of the shell as stable JSON, read from a runtime and nothing else.
//!
//! The element tree of the shell as stable JSON. It reads a [`Runtime`] and nothing else, so the native tests and the
//! browser build (`apps/web-rune`, E8.4.1) dump the tree with the same function; a headless run and a page differ only in who
//! owns the runtime.

use crate::{State, WINDOW_SIZE};
use rune::Runtime;
use serde_json::{Value, json};

/// The element tree as JSON: the window size and one object for each element (`path`, `key`, `role`, `label`, `text`, `rect`
/// as x, y, width and height in points, `fill` as hex, `radius`, `opacity`, `scale` (the zoom the element is drawn at, with its
/// ancestors'), `focusable` and the index of its `parent`).
/// Floats are rounded to hundredths and colours are hex, so the text does not depend on how floats print.
pub fn tree(rt: &Runtime<State>) -> Value {
    tree_sized(rt, WINDOW_SIZE)
}

/// [`tree`] for a window of another size: a browser page is as big as its viewport.
pub fn tree_sized(rt: &Runtime<State>, window: (f32, f32)) -> Value {
    let round = |v: f32| (f64::from(v) * 100.0).round() / 100.0;
    let elements: Vec<Value> = rt
        .elements()
        .into_iter()
        .map(|e| {
            json!({
                "path": e.path,
                "key": e.key,
                "role": e.role,
                "label": e.label,
                "text": e.text,
                "rect": e.rect.map(round),
                "fill": e.fill.hex(),
                "radius": round(e.radius),
                "opacity": round(e.opacity),
                "scale": round(e.scale),
                "focusable": e.focusable,
                "parent": e.parent,
            })
        })
        .collect();
    json!({ "window": [window.0, window.1], "elements": elements })
}

/// [`tree`] as pretty text with a closing newline, the text of a golden file.
pub fn tree_text(rt: &Runtime<State>) -> String {
    let mut text = serde_json::to_string_pretty(&tree(rt)).expect("json");
    text.push('\n');
    text
}
