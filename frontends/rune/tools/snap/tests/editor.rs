//! The editor layout through the real command (E8.3.3): each named state of the editor root is dumped twice and the two dumps are
//! the same bytes, and the dump is the golden of that state. A golden is the element tree and the state of the app layer after
//! the steps of the state; `MELDFRAME_UPDATE_GOLDEN=1` writes them and the diff of the pull request says what changed.
//!
//! The states of the Layers panel in the left card are the rows with a selection, with a folded node, with other actors' changes, of
//! an empty file and of the hostile names of `hostile-names-e2e.mjs` (U9).
//!
//! The states are the layout at 1440 by 900 and 1280 by 800, the Activity tab (the wider right card), the Layers card folded by
//! Option+1, both cards folded by Option+1 and Option+2, and a tool chosen by a press. They are headless on Linux: no window of
//! the platform and no GPU are involved.

use serde_json::Value;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::atomic::{AtomicUsize, Ordering};

/// Every state of the editor root, in the order of the golden files.
const STATES: [&str; 13] = [
    "editor",
    "editor_1280",
    "editor_activity",
    "editor_activity_1280",
    "editor_folded_left",
    "editor_folded",
    "editor_tool",
    "editor_layers_selected",
    "editor_layers_folded",
    "editor_layers_actors",
    "editor_layers_empty",
    "editor_layers_hostile",
    "editor_offline",
];

/// A directory of this call's own: the tests of a file run in parallel and may dump the same state at the same time.
fn scratch(name: &str) -> PathBuf {
    static CALLS: AtomicUsize = AtomicUsize::new(0);
    let n = CALLS.fetch_add(1, Ordering::Relaxed);
    let dir =
        std::env::temp_dir().join(format!("meldframe-snap-{name}-{}-{n}", std::process::id()));
    std::fs::create_dir_all(&dir).expect("a scratch directory");
    dir
}

fn run(state: &str, out: &Path) {
    let o = Command::new(env!("CARGO_BIN_EXE_meldframe-snap"))
        .args([state, "--dump", &out.display().to_string()])
        .output()
        .expect("the command starts");
    assert!(
        o.status.success(),
        "{state}: {}",
        String::from_utf8_lossy(&o.stderr)
    );
}

fn golden_path(state: &str) -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("tests/golden")
        .join(format!("{state}.json"))
}

fn dump(state: &str) -> Value {
    let dir = scratch(state);
    let file = dir.join("dump.json");
    run(state, &file);
    let value = serde_json::from_slice(&std::fs::read(&file).expect("a dump")).expect("json");
    std::fs::remove_dir_all(&dir).ok();
    value
}

fn element<'a>(d: &'a Value, key: &str) -> Option<&'a Value> {
    d["elements"]
        .as_array()
        .expect("elements")
        .iter()
        .find(|e| e["key"] == key)
}

fn rect(d: &Value, key: &str) -> [f64; 4] {
    let r = &element(d, key).unwrap_or_else(|| panic!("no element keyed {key}"))["rect"];
    [0, 1, 2, 3].map(|i| r[i].as_f64().expect("a number"))
}

#[test]
fn each_state_is_byte_stable_across_two_runs_and_is_its_golden() {
    for state in STATES {
        let dir = scratch(state);
        let (a, b) = (dir.join("a.json"), dir.join("b.json"));
        run(state, &a);
        run(state, &b);
        let (a, b) = (std::fs::read(a).unwrap(), std::fs::read(b).unwrap());
        assert!(a == b, "{state}: two runs of the same state differ");
        let file = golden_path(state);
        if std::env::var_os("MELDFRAME_UPDATE_GOLDEN").is_some() {
            std::fs::write(&file, &a).expect("the golden is written");
        } else {
            let want = std::fs::read(&file).unwrap_or_else(|e| {
                panic!(
                    "{}: {e}; MELDFRAME_UPDATE_GOLDEN=1 writes it",
                    file.display()
                )
            });
            assert!(want == a, "{state} differs from its golden");
        }
        std::fs::remove_dir_all(&dir).ok();
    }
}

#[test]
fn the_states_are_at_the_size_they_name_with_the_panels_the_app_layer_holds() {
    let cases = [
        ("editor", [1440.0, 900.0], (true, true), "design"),
        ("editor_1280", [1280.0, 800.0], (true, true), "design"),
        ("editor_activity", [1440.0, 900.0], (true, true), "activity"),
        (
            "editor_folded_left",
            [1440.0, 900.0],
            (false, true),
            "design",
        ),
        ("editor_folded", [1440.0, 900.0], (false, false), "design"),
    ];
    for (state, window, (layers, right), tab) in cases {
        let d = dump(state);
        assert_eq!(d["window"], serde_json::json!(window), "{state}");
        let panels = &d["app"]["panels"];
        assert_eq!(panels["layers"], layers, "{state}: the Layers card");
        assert_eq!(panels["properties"], right, "{state}: the right card");
        assert_eq!(d["app"]["rightTab"], tab, "{state}");
        // The tree draws what the app layer holds: an open card or its folded form, never both.
        assert_eq!(element(&d, "layers-card").is_some(), layers, "{state}");
        assert_eq!(element(&d, "top-left-card").is_some(), !layers, "{state}");
        assert_eq!(element(&d, "right-card").is_some(), right, "{state}");
        assert_eq!(element(&d, "top-right-card").is_some(), !right, "{state}");
    }
}

#[test]
fn the_regions_of_each_size_are_the_ones_of_the_design() {
    for (state, w, h, right) in [
        ("editor", 1440.0, 900.0, 288.0),
        ("editor_1280", 1280.0, 800.0, 288.0),
        ("editor_activity", 1440.0, 900.0, 360.0),
        ("editor_activity_1280", 1280.0, 800.0, 360.0),
    ] {
        let d = dump(state);
        assert_eq!(
            rect(&d, "layers-card"),
            [12.0, 12.0, 260.0, h - 24.0],
            "{state}"
        );
        assert_eq!(
            rect(&d, "right-card"),
            [w - 12.0 - right, 12.0, right, h - 24.0],
            "{state}"
        );
        assert_eq!(
            rect(&d, "canvas-region"),
            [272.0, 0.0, w - 272.0 - 12.0 - right, h],
            "{state}"
        );
        let bar = rect(&d, "toolbar");
        assert!(
            bar[0] - 272.0 >= 16.0,
            "{state}: the bar clears the Layers card"
        );
        assert!(
            (w - 12.0 - right) - (bar[0] + bar[2]) >= 16.0,
            "{state}: the bar clears the right card"
        );
    }
}

#[test]
fn a_press_on_a_tool_changes_the_tool_in_the_dump() {
    let d = dump("editor_tool");
    assert_eq!(d["app"]["tool"], "rectangle");
    assert_eq!(d["steps"], 1);
}

/// What a screen must never show: the controls and the bidirectional and zero-width characters of the hostile names.
fn hidden(s: &str) -> bool {
    s.chars().any(|c| {
        matches!(c,
            '\u{00ad}' | '\u{200b}'..='\u{200f}' | '\u{202a}'..='\u{202e}' | '\u{2060}'..='\u{206f}'
            | '\u{2800}' | '\u{3164}' | '\u{feff}')
            || c.is_control()
    })
}

fn text(d: &Value, key: &str) -> Option<String> {
    element(d, key)?["text"].as_str().map(str::to_owned)
}

#[test]
fn the_layers_panel_shows_the_rows_of_the_app_layer_in_the_left_card() {
    let d = dump("editor");
    let card = rect(&d, "layers-card");
    let list = rect(&d, "layer-list");
    // The rows are inside the card, under its header, and one of them is the front node of the page.
    assert!(list[0] >= card[0] && list[0] + list[2] <= card[0] + card[2]);
    assert!(list[1] >= card[1] + 52.0);
    assert_eq!(text(&d, "name-root").as_deref(), Some("Page"));
    assert_eq!(text(&d, "name-r1").as_deref(), Some("Box"));
    let d = dump("editor_layers_empty");
    assert_eq!(
        text(&d, "layers-empty").as_deref(),
        Some("Nothing here yet.")
    );
}

#[test]
fn a_press_on_a_row_and_on_a_disclosure_change_the_app_state_in_the_dump() {
    let d = dump("editor_layers_selected");
    assert_eq!(d["app"]["selection"], serde_json::json!(["r1"]));
    let d = dump("editor_layers_folded");
    assert_eq!(d["app"]["panels"]["collapsed"], serde_json::json!(["f1"]));
    assert!(element(&d, "layer-f1").is_some() && element(&d, "layer-r1").is_none());
    assert!(d["app"]["selection"].as_array().unwrap().is_empty());
}

#[test]
fn the_actors_of_the_rows_are_named_and_your_own_change_has_no_label() {
    let d = dump("editor_layers_actors");
    assert_eq!(text(&d, "actor-name-r1").as_deref(), Some("claude"));
    assert_eq!(text(&d, "actor-name-f1").as_deref(), Some("dev"));
    assert!(
        element(&d, "actor-r2").is_none(),
        "user:desktop is this window"
    );
}

#[test]
fn hostile_names_reach_the_tree_clean() {
    let d = dump("editor_layers_hostile");
    assert_eq!(text(&d, "name-hero").as_deref(), Some("Hero x"));
    assert_eq!(text(&d, "name-title").as_deref(), Some("Title x"));
    assert_eq!(text(&d, "name-blank").as_deref(), Some("(no name)"));
    assert_eq!(text(&d, "actor-name-hero").as_deref(), Some("\u{1F300}x"));
    // A name of 256 characters is cut by its style: it ends inside its button, which ends inside the card.
    assert_eq!(text(&d, "name-long").map(|t| t.chars().count()), Some(256));
    let (name, pick, card) = (
        rect(&d, "name-long"),
        rect(&d, "pick-long"),
        rect(&d, "layers-card"),
    );
    assert!(name[2] > 0.0 && name[0] + name[2] <= pick[0] + pick[2] + 0.01);
    assert!(pick[0] + pick[2] <= card[0] + card[2]);
    for e in d["elements"].as_array().unwrap() {
        for field in ["text", "label"] {
            if let Some(s) = e[field].as_str() {
                assert!(
                    !hidden(s),
                    "{:?} of {:?} holds a hidden character",
                    s,
                    e["key"]
                );
            }
        }
    }
}

#[test]
fn a_folded_layers_card_still_shows_the_file_name_inside_itself() {
    for state in ["editor_folded_left", "editor_folded"] {
        let d = dump(state);
        let (card, name) = (rect(&d, "top-left-card"), rect(&d, "file-name"));
        assert!(name[2] > 0.0, "{state}: the name has a width {name:?}");
        assert!(
            name[0] >= card[0] && name[0] + name[2] <= card[0] + card[2],
            "{state}"
        );
        assert_eq!(
            text(&d, "file-name").as_deref(),
            Some("Untitled"),
            "{state}"
        );
    }
}
