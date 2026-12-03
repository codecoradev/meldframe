//! What the tests share: the real app layer behind the views, the helpers over the headless runtime (find an element by key, press, type a
//! key, Tab to a control, settle the frames) and the states that have a golden.
// Each test file uses some of these.
#![allow(dead_code)]

pub mod live;

use rune::{ElementInfo, Runtime};

pub fn settle<S>(rt: &mut Runtime<S>) {
    for _ in 0..4 {
        rt.frame(0.0);
    }
    rt.settle_all();
    rt.frame(0.0);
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

/// The accessibility node keyed `key`, as JSON.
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
