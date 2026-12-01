//! Helpers over the headless runtime: find an element by key, press, type a key, Tab to a control, settle the frames.

use rune::{ElementInfo, Runtime};

pub fn settle<S>(rt: &mut Runtime<S>) {
    for _ in 0..4 {
        rt.frame(0.0);
    }
    rt.settle_all();
    rt.frame(0.0);
}

/// Let the entrance of an open dialog and the exit of a closed one finish, as a window's frames do.
pub fn rest<S>(rt: &mut Runtime<S>) {
    for _ in 0..40 {
        rt.frame(1.0 / 60.0);
    }
}

pub fn element<S>(rt: &Runtime<S>, key: &str) -> Option<ElementInfo> {
    rt.elements()
        .into_iter()
        .find(|e| e.key.as_deref() == Some(key))
}

#[track_caller]
pub fn rect<S>(rt: &Runtime<S>, key: &str) -> [f32; 4] {
    element(rt, key)
        .unwrap_or_else(|| panic!("no element keyed {key}"))
        .rect
}

/// The text of the element keyed `key`.
pub fn text<S>(rt: &Runtime<S>, key: &str) -> Option<String> {
    element(rt, key).and_then(|e| e.text)
}

pub fn press<S>(rt: &mut Runtime<S>, key: &str) {
    let (x, y) = rt
        .find(key)
        .unwrap_or_else(|| panic!("no element keyed {key}"));
    rt.pointer_down(x, y);
    rt.pointer_up(x, y);
    settle(rt);
}

pub fn key<S>(rt: &mut Runtime<S>, key: rune::Key) {
    rt.key(rune::KeyEvent {
        key,
        mods: rune::Mods::default(),
    });
    settle(rt);
}

pub fn focused<S>(rt: &Runtime<S>) -> Option<String> {
    rt.elements()
        .into_iter()
        .find(|e| e.focused)
        .and_then(|e| e.key)
}

/// Tab until the control keyed `to` has the focus.
#[track_caller]
pub fn tab_to<S>(rt: &mut Runtime<S>, to: &str) {
    for _ in 0..40 {
        key(rt, rune::Key::Tab);
        if focused(rt).as_deref() == Some(to) {
            return;
        }
    }
    panic!("Tab never reached {to}: {:?}", focused(rt));
}

/// The text of the first element whose accessibility node is keyed `key` and has the role `role`'s name.
pub fn node<S>(rt: &Runtime<S>, key: &str) -> serde_json::Value {
    fn find(v: &serde_json::Value, key: &str) -> Option<serde_json::Value> {
        if v["key"] == key {
            return Some(v.clone());
        }
        v["children"].as_array()?.iter().find_map(|c| find(c, key))
    }
    find(&rt.accessibility_json(), key).unwrap_or_else(|| panic!("no accessibility node {key}"))
}

/// The golden `name` of this crate's `tests/golden`: the tree of the window as `meldframe-kit/1` JSON, byte for byte.
/// `MELDFRAME_UPDATE_GOLDEN=1` writes the file instead.
#[track_caller]
pub fn golden<S>(name: &str, rt: &Runtime<S>) {
    let mut text =
        serde_json::to_string_pretty(&meldframe_ui_rune::gallery::dump(rt)).expect("json");
    text.push('\n');
    let file = std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("tests/golden")
        .join(format!("{name}.json"));
    if std::env::var_os("MELDFRAME_UPDATE_GOLDEN").is_some() {
        std::fs::write(&file, &text).expect("the golden is written");
        return;
    }
    let want = std::fs::read_to_string(&file).unwrap_or_else(|e| {
        panic!(
            "{}: {e}; MELDFRAME_UPDATE_GOLDEN=1 writes it",
            file.display()
        )
    });
    assert!(
        want == text,
        "{name} differs from its golden; MELDFRAME_UPDATE_GOLDEN=1 writes it, and the diff says what changed"
    );
}

/// Every text, label and description of the window and of its accessibility tree, to ask whether a character is anywhere in them.
pub fn all_text<S>(rt: &Runtime<S>) -> Vec<String> {
    let mut out = Vec::new();
    for e in rt.elements() {
        out.extend([e.text, e.label, e.description].into_iter().flatten());
    }
    out.push(rt.accessibility_json().to_string());
    out
}

/// The accessibility states of a node, each as a word (`"selected"` is not `"unselected"`).
pub fn states(node: &serde_json::Value) -> Vec<String> {
    node["states"].as_array().map_or(Vec::new(), |a| {
        a.iter()
            .filter_map(|s| s.as_str().map(String::from))
            .collect()
    })
}
