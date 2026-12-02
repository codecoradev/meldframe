//! The editor layout through the real command (E8.3.3): each named state of the editor root is dumped twice and the two dumps are
//! the same bytes, and the dump is the golden of that state. A golden is the element tree and the state of the app layer after
//! the steps of the state; `MELDFRAME_UPDATE_GOLDEN=1` writes them and the diff of the pull request says what changed.
//!
//! The states are the layout at 1440 by 900 and 1280 by 800, the Activity tab (the wider right card), the Layers card folded by
//! Option+1, both cards folded by Option+1 and Option+2, and a tool chosen by a press. They are headless on Linux: no window of
//! the platform and no GPU are involved.

use serde_json::Value;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::atomic::{AtomicUsize, Ordering};

/// Every state of the editor root, in the order of the golden files.
const STATES: [&str; 7] = [
    "editor",
    "editor_1280",
    "editor_activity",
    "editor_activity_1280",
    "editor_folded_left",
    "editor_folded",
    "editor_tool",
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
