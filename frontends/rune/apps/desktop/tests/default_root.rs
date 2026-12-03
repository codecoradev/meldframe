//! The root the shell opens (E8.3.3): the editor, at the size the editor is checked at, and the bar only when a caller asks for it
//! by name. The desktop binary (`main.rs`) and the browser page both build their window from `entry_spec`; what most of these read
//! is that spec, through Rune's headless runtime, so a change of the default is a red test here and not a surprise in a window; the last
//! reads that `main.rs` builds its window from it with `false` (the page has the same check in `meldframe-web-rune`, `tests/scene.rs`).

use meldframe_desktop::editor::{Root, spec};
use meldframe_desktop::{EDITOR_WINDOW_SIZE, State, WINDOW_SIZE, entry_spec};
use rune::{Env, Runtime};

fn window(spec: rune::AppSpec<State>) -> Runtime<State> {
    rune::text::set_system_fonts(false);
    let size = spec.size;
    let mut rt = rune::App::new(spec).headless_runtime(size, Env::new(true, 1.0));
    rt.frame(0.0);
    rt.frame(0.0);
    rt
}

fn keys(rt: &Runtime<State>) -> Vec<String> {
    rt.elements().into_iter().filter_map(|e| e.key).collect()
}

#[test]
fn the_root_that_opens_is_the_editor_and_not_the_bar() {
    assert_eq!(Root::default(), Root::Editor);
    let rt = window(entry_spec(false, State::offline));
    let keys = keys(&rt);
    for key in [
        "editor",
        "layers-card",
        "right-card",
        "canvas-host",
        "toolbar",
    ] {
        assert!(keys.iter().any(|k| k == key), "no element {key}");
    }
    assert!(
        !keys.iter().any(|k| k == "bar" || k == "move"),
        "the bar of Move and Undo is not drawn by default"
    );
}

#[test]
fn the_default_window_opens_at_the_size_the_editor_is_checked_at() {
    assert_eq!(entry_spec(false, State::offline).size, EDITOR_WINDOW_SIZE);
    assert_eq!(EDITOR_WINDOW_SIZE, (1280.0, 800.0));
    assert!(
        EDITOR_WINDOW_SIZE.0 > WINDOW_SIZE.0,
        "the bar's window is too small for two cards and a canvas"
    );
}

#[test]
fn the_bar_is_what_a_caller_gets_by_naming_it() {
    for spec in [
        spec(Root::Bar, State::offline),
        entry_spec(true, State::offline),
    ] {
        assert_eq!(spec.size, WINDOW_SIZE);
        let keys = keys(&window(spec));
        assert!(keys.iter().any(|k| k == "bar"));
        assert!(!keys.iter().any(|k| k == "editor"));
    }
}

/// The code of a source file with its comments and spaces left out: `main.rs` cannot be called from a test, and the binary's own `--tree`
/// needs a GPU adapter, so the wiring of the entry point is read from its text.
fn code_of(path: &str) -> String {
    let text = std::fs::read_to_string(path).unwrap_or_else(|e| panic!("{path}: {e}"));
    text.lines()
        .filter(|l| !l.trim_start().starts_with("//"))
        .collect::<String>()
        .split_whitespace()
        .collect()
}

#[test]
fn the_binary_opens_the_editor_through_the_one_entry_spec() {
    let main = code_of(concat!(env!("CARGO_MANIFEST_DIR"), "/src/main.rs"));
    assert!(
        main.contains("meldframe_desktop::entry_spec(false,"),
        "main.rs builds its window from entry_spec(false, ..)"
    );
    for other in ["::spec(", "Root::", "editor::", "entry_spec(true"] {
        assert!(
            !main.contains(other),
            "main.rs picks a root itself: {other}"
        );
    }
}
