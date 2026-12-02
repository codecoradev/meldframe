//! The command on its named states (E8.3.11): `meldframe-snap <state>` writes the element tree dump (and a PNG when asked), and
//! the scripted input of a state, or of `--script`, runs before the dump. The tests run the real binary and read what it wrote.
//!
//! The PNG part needs a GPU adapter, and its pixels are an adapter's: it runs only where `VK_ICD_FILENAMES` names SwiftShader's
//! Vulkan (as `apps/desktop/tests/render.rs` does) and otherwise prints SKIPPED. `MELDFRAME_REQUIRE_GPU=1` makes that a failure.

use serde_json::Value;
use std::path::{Path, PathBuf};
use std::process::{Command, Output};

fn scratch(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("meldframe-snap-{name}-{}", std::process::id()));
    std::fs::create_dir_all(&dir).expect("a scratch directory");
    dir
}

fn run(args: &[&str]) -> Output {
    Command::new(env!("CARGO_BIN_EXE_meldframe-snap"))
        .args(args)
        .output()
        .expect("the command starts")
}

fn dump(state: &str, extra: &[&str], out: &Path) -> Value {
    let file = out.display().to_string();
    let mut args = vec![state, "--dump", &file];
    args.extend_from_slice(extra);
    let o = run(&args);
    assert!(
        o.status.success(),
        "{state}: {}",
        String::from_utf8_lossy(&o.stderr)
    );
    serde_json::from_slice(&std::fs::read(out).expect("the dump is written")).expect("json")
}

fn selection(d: &Value) -> Vec<&str> {
    d["app"]["selection"]
        .as_array()
        .expect("a selection list")
        .iter()
        .map(|v| v.as_str().expect("an id"))
        .collect()
}

fn element<'a>(d: &'a Value, key: &str) -> &'a Value {
    d["elements"]
        .as_array()
        .expect("elements")
        .iter()
        .find(|e| e["key"] == key)
        .unwrap_or_else(|| panic!("no element keyed {key}"))
}

#[test]
fn a_named_state_is_dumped_with_the_element_tree_and_the_app_state() {
    let dir = scratch("dump");
    let d = dump("fixture", &[], &dir.join("fixture.json"));
    assert_eq!(d["format"], "meldframe-snap/1");
    assert_eq!(d["state"], "fixture");
    assert!(
        selection(&d).is_empty(),
        "nothing is selected before a click"
    );
    assert_eq!(d["app"]["connection"]["type"], "live");
    assert_eq!(element(&d, "status")["text"], "Connected");
    assert!(
        d["app"]["nodes"].as_array().is_some_and(|n| n.len() == 4),
        "the four nodes of the file"
    );
    std::fs::remove_dir_all(&dir).ok();
}

#[test]
fn a_scripted_click_changes_the_selection_in_the_dump() {
    let dir = scratch("click");
    let before = dump("fixture", &[], &dir.join("a.json"));
    assert!(selection(&before).is_empty());

    // The state `selected` is the same file with a click on the box in its own steps.
    let named = dump("selected", &[], &dir.join("b.json"));
    assert_eq!(selection(&named), ["r1"]);

    // And the same click from a script file on the plain state; a point over nothing then clears it.
    let script = dir.join("script.json");
    std::fs::write(&script, r#"[{"click_canvas": [120, 120]}]"#).expect("script");
    let by_script = dump(
        "fixture",
        &["--script", script.to_str().unwrap()],
        &dir.join("c.json"),
    );
    assert_eq!(selection(&by_script), ["r1"]);
    std::fs::write(
        &script,
        r#"[{"click_canvas": [120, 120]}, {"click": [880, 600]}]"#,
    )
    .expect("script");
    let cleared = dump(
        "fixture",
        &["--script", script.to_str().unwrap()],
        &dir.join("d.json"),
    );
    assert!(selection(&cleared).is_empty());
    std::fs::remove_dir_all(&dir).ok();
}

#[test]
fn a_button_a_key_and_a_raw_action_replay_through_the_app_layer() {
    let dir = scratch("steps");
    let script = dir.join("script.json");
    // Select the box, press the Move button (a coarse nudge to the right: 10 units), then undo it with the button.
    std::fs::write(
        &script,
        r#"[{"action": {"type": "select", "ids": ["r1"]}}, {"press": "move"}]"#,
    )
    .expect("script");
    let moved = dump(
        "fixture",
        &["--script", script.to_str().unwrap()],
        &dir.join("m.json"),
    );
    let x = |d: &Value| {
        d["app"]["nodes"]
            .as_array()
            .unwrap()
            .iter()
            .find(|n| n["id"] == "r1")
            .unwrap()["x"]
            .as_f64()
            .unwrap()
    };
    assert_eq!(x(&moved), 20.0);
    assert_eq!(moved["app"]["history"]["canUndo"], true);

    std::fs::write(
        &script,
        r#"[{"action": {"type": "select", "ids": ["r1"]}}, {"press": "move"}, {"press": "undo"}]"#,
    )
    .expect("script");
    let undone = dump(
        "fixture",
        &["--script", script.to_str().unwrap()],
        &dir.join("u.json"),
    );
    assert_eq!(x(&undone), 10.0);

    // A key goes through the key table of the app layer: an arrow key with the canvas focused nudges the selection by 1.
    std::fs::write(
        &script,
        r#"[{"action": {"type": "select", "ids": ["r1"]}}, {"key": "ArrowRight"}]"#,
    )
    .expect("script");
    let keyed = dump(
        "fixture",
        &["--script", script.to_str().unwrap()],
        &dir.join("k.json"),
    );
    assert_eq!(x(&keyed), 11.0);
    std::fs::remove_dir_all(&dir).ok();
}

#[test]
fn the_dump_is_byte_stable_across_two_runs() {
    let dir = scratch("stable");
    let (a, b) = (dir.join("a.json"), dir.join("b.json"));
    dump("selected", &[], &a);
    dump("selected", &[], &b);
    assert_eq!(
        std::fs::read(&a).unwrap(),
        std::fs::read(&b).unwrap(),
        "two runs give the same bytes"
    );
    std::fs::remove_dir_all(&dir).ok();
}

#[test]
fn an_unknown_state_a_bad_script_and_a_missing_button_are_refused_with_a_message() {
    let o = run(&["no-such-state"]);
    assert!(!o.status.success());
    assert!(
        String::from_utf8_lossy(&o.stderr).contains("fixture"),
        "the message names the states there are"
    );

    let dir = scratch("refused");
    let script = dir.join("script.json");
    for bad in [r#"[{"press": "nowhere"}]"#, r#"[{"jump": 1}]"#, "not json"] {
        std::fs::write(&script, bad).expect("script");
        let o = run(&["fixture", "--script", script.to_str().unwrap()]);
        assert!(!o.status.success(), "{bad} is refused");
        assert!(!o.stderr.is_empty(), "{bad} says why");
    }
    std::fs::remove_dir_all(&dir).ok();
}

#[test]
fn the_png_is_written_and_stable_where_a_software_adapter_is_named() {
    let software = std::env::var("VK_ICD_FILENAMES").is_ok_and(|v| v.contains("swiftshader"));
    if !software {
        assert!(
            std::env::var_os("MELDFRAME_REQUIRE_GPU").is_none(),
            "MELDFRAME_REQUIRE_GPU is set and VK_ICD_FILENAMES names no SwiftShader ICD"
        );
        eprintln!(
            "SKIPPED: VK_ICD_FILENAMES does not name SwiftShader's Vulkan; the PNG is an adapter's"
        );
        return;
    }
    let dir = scratch("png");
    let png = |name: &str, state: &str| {
        let (png, json) = (
            dir.join(format!("{name}.png")),
            dir.join(format!("{name}.json")),
        );
        let o = run(&[
            state,
            "--png",
            png.to_str().unwrap(),
            "--dump",
            json.to_str().unwrap(),
        ]);
        assert!(o.status.success(), "{}", String::from_utf8_lossy(&o.stderr));
        assert!(json.exists(), "the dump is written beside the PNG");
        std::fs::read(&png).expect("the PNG is written")
    };
    let (a, b) = (png("a", "selected"), png("b", "selected"));
    assert!(a.starts_with(b"\x89PNG"));
    assert_eq!(a, b, "two runs give the same bytes");
    assert_ne!(
        a,
        png("plain", "fixture"),
        "the replayed click is in the picture"
    );
    std::fs::remove_dir_all(&dir).ok();
}

fn rect(d: &Value, key: &str) -> Vec<f64> {
    element(d, key)["rect"]
        .as_array()
        .expect("a rect")
        .iter()
        .map(|v| v.as_f64().expect("a number"))
        .collect()
}

fn has(d: &Value, key: &str) -> bool {
    d["elements"]
        .as_array()
        .expect("elements")
        .iter()
        .any(|e| e["key"] == key)
}

#[test]
fn a_selection_has_its_box_and_its_handles_in_the_dump() {
    let dir = scratch("overlay");
    let d = dump("selected", &[], &dir.join("a.json"));
    assert_eq!(selection(&d), ["r1"]);
    // `r1` is at (110, 110) in the world, 50 by 40; the canvas is under a bar of 40 points, so its box is at (110, 150).
    assert_eq!(rect(&d, "selection"), [110.0, 150.0, 50.0, 40.0]);
    assert_eq!(rect(&d, "handle-nw"), [106.0, 146.0, 8.0, 8.0]);
    assert!(
        has(&d, "handle-se") && has(&d, "handle-e"),
        "a box of 50 by 40 offers the edges too"
    );
    assert!(!has(&d, "marquee") && !has(&d, "hover"));
    assert_eq!(element(&d, "canvas")["scale"], 1.0);
    std::fs::remove_dir_all(&dir).ok();
}

#[test]
fn a_gesture_left_in_progress_shows_in_the_dump() {
    let dir = scratch("marquee");
    let d = dump("marquee", &[], &dir.join("a.json"));
    assert_eq!(d["app"]["pointer"]["gesture"]["type"], "marquee");
    // From (20, 590) to (420, 90) on the canvas.
    assert_eq!(rect(&d, "marquee"), [20.0, 130.0, 400.0, 500.0]);
    assert!(selection(&d).is_empty(), "the release has not happened");
    std::fs::remove_dir_all(&dir).ok();
}

#[test]
fn a_zoomed_camera_scales_the_scene_and_not_the_handles() {
    let dir = scratch("zoomed");
    let d = dump("zoomed", &[], &dir.join("a.json"));
    assert_eq!(d["app"]["camera"]["zoom"], 2.0);
    assert_eq!(element(&d, "canvas")["scale"], 2.0);
    assert_eq!(selection(&d), ["r1"], "the click went through the camera");
    // Twice as large on the screen, and a handle is still 8 points.
    assert_eq!(rect(&d, "selection")[2..], [100.0, 80.0]);
    assert_eq!(rect(&d, "handle-se")[2..], [8.0, 8.0]);
    std::fs::remove_dir_all(&dir).ok();
}

/// `--kit` renders one control of the Rune UI kit on a page of its own (E8.3.1): the same dump as the goldens of `meldframe-ui-rune`.
#[test]
fn a_control_of_the_kit_is_dumped_twice_with_the_same_bytes_and_a_wrong_scene_is_refused() {
    let dir = scratch("kit");
    let (a, b) = (dir.join("a.json"), dir.join("b.json"));
    let args = |out: &Path| {
        run(&[
            "--kit",
            "button-primary:hover:dark",
            "--dump",
            &out.display().to_string(),
        ])
    };
    assert!(args(&a).status.success() && args(&b).status.success());
    let (first, second) = (
        std::fs::read(&a).expect("a dump"),
        std::fs::read(&b).expect("a dump"),
    );
    assert!(first == second, "two runs give the same bytes");
    let d: Value = serde_json::from_slice(&first).expect("json");
    assert_eq!(d["format"], "meldframe-kit/1");
    let button = element(&d, "subject");
    assert_eq!(
        (button["role"].as_str(), button["label"].as_str()),
        (Some("button"), Some("Save"))
    );
    assert_eq!(button["fill"], "#1d4ed8ff", "hover is accent-hover");
    // A state the control has no meaning for, an unknown control and a state with a script are refused (exit 2) with the words.
    for (args, said) in [
        (vec!["--kit", "field:selected:dark"], "has no state"),
        (vec!["--kit", "dial:default:dark"], "no control"),
        (vec!["--kit", "switch:on:dark"], "has no state"),
        (
            vec!["--kit", "switch:default"],
            "is not <control>:<state>:<theme>",
        ),
        (
            vec!["--kit", "switch:default:dark", "fixture"],
            "takes no state",
        ),
    ] {
        let o = run(&args);
        assert_eq!(o.status.code(), Some(2), "{args:?}");
        assert!(
            String::from_utf8_lossy(&o.stderr).contains(said),
            "{args:?}: {}",
            String::from_utf8_lossy(&o.stderr)
        );
    }
    std::fs::remove_dir_all(&dir).ok();
}

/// How opaque the element keyed `key` is in a dump (a button that cannot be used is drawn faded).
fn opacity(d: &Value, key: &str) -> f64 {
    element(d, key)["opacity"].as_f64().expect("a number")
}

#[test]
fn move_is_enabled_once_a_node_is_selected_and_faded_while_nothing_is() {
    let dir = scratch("move");
    // Nothing is selected: the app layer would refuse the nudge, so the button is faded.
    let none = dump("fixture", &[], &dir.join("none.json"));
    assert_eq!(
        opacity(&none, "move"),
        f64::from(meldframe_ui_rune::bound::opacity::DISABLED)
    );
    // A node is selected (the state `selected` clicks a box): Move can be used and is drawn whole. The dump is of the window at
    // rest, so the fade has finished by then, which an earlier dump taken mid-spring did not show.
    let some = dump("selected", &[], &dir.join("some.json"));
    assert_eq!(selection(&some), ["r1"]);
    assert_eq!(opacity(&some, "move"), 1.0);
    std::fs::remove_dir_all(&dir).ok();
}
