//! The element tree of the panel as stable JSON, the same shape the kit's gallery dumps (`meldframe-kit/1`, here
//! `meldframe-properties/1`), and the golden of a scene in both themes.

use super::{Rt, Shown, window, window_laid};
use meldframe_protocol::Node;
use meldframe_ui_rune::bound::Theme;
use rune::Runtime;
use serde_json::{Value, json};
use std::path::PathBuf;

fn round(v: f32) -> f64 {
    (f64::from(v) * 100.0).round() / 100.0
}

/// The window, an object for each element (path, key, role, label, text, rect, fill, border, ink and more) and the accessibility tree.
pub fn dump(rt: &Runtime<Shown>) -> Value {
    let elements: Vec<Value> = rt
        .elements()
        .into_iter()
        .map(|e| {
            json!({
                "path": e.path, "key": e.key, "role": e.role, "label": e.label, "description": e.description,
                "text": e.text, "rect": e.rect.map(round), "fill": e.fill.hex(),
                "border": e.border_color.map(|c| c.hex()), "ink": e.text_color.map(|c| c.hex()),
                "radius": round(e.radius), "opacity": round(e.opacity), "focusable": e.focusable,
                "inert": e.inert, "parent": e.parent,
            })
        })
        .collect();
    json!({
        "format": "meldframe-properties/1",
        "window": [rt.window_viewport().0, rt.window_viewport().1],
        "elements": elements,
        "a11y": rt.accessibility_json(),
    })
}

fn text(value: &Value) -> String {
    let mut text = serde_json::to_string_pretty(value).expect("json");
    text.push('\n');
    text
}

/// A scene in both themes as one dump: `{scene, themes: {theme: dump}}`.
pub fn matrix(scene: &str, file: &dyn Fn() -> Vec<Node>, select: &[&str], laid: bool) -> Value {
    let mut themes = serde_json::Map::new();
    for theme in Theme::ALL {
        let rt: Rt = if laid {
            window_laid(file(), select, theme)
        } else {
            window(file(), select, theme)
        };
        themes.insert(theme.name().to_owned(), dump(&rt));
    }
    json!({ "scene": scene, "themes": themes })
}

/// Checks a scene against its golden file, and that two runs write the same bytes. `MELDFRAME_UPDATE_GOLDEN=1` writes the golden.
pub fn golden(scene: &str, file: &dyn Fn() -> Vec<Node>, select: &[&str], laid: bool) {
    let (first, second) = (
        text(&matrix(scene, file, select, laid)),
        text(&matrix(scene, file, select, laid)),
    );
    assert!(first == second, "{scene}: two runs give the same bytes");
    let path = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("tests/golden")
        .join(format!("{scene}.json"));
    if std::env::var_os("MELDFRAME_UPDATE_GOLDEN").is_some() {
        std::fs::write(&path, &first).expect("the golden is written");
        return;
    }
    let want = std::fs::read_to_string(&path).unwrap_or_else(|e| {
        panic!(
            "{}: {e}; MELDFRAME_UPDATE_GOLDEN=1 writes it",
            path.display()
        )
    });
    assert!(
        want == first,
        "{scene} differs from its golden; MELDFRAME_UPDATE_GOLDEN=1 writes it, and the diff says what changed"
    );
}
