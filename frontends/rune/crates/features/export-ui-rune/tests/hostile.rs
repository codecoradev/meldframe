//! The hostile names scenario of `hostile-names-e2e.mjs` for the Export section (U9): a frame whose name holds U+202E and U+200B, a
//! name that is only hidden characters, a name that is a device name of Windows and a very long one. The text is made safe where it
//! enters the app layer (the stem of the file name is `file_stem`, the name `meldframe_text::label`); the view cleans nothing, so
//! what it shows is what the app layer gave, and these tests ask the tree through the real app layer.

mod common;

use common::live::*;
use common::*;
use meldframe_ui_rune::bound::Theme;

const HIDDEN: [char; 6] = [
    '\u{202e}', '\u{200b}', '\u{2800}', '\u{feff}', '\u{3164}', '\u{2066}',
];

fn shown(name: &str) -> LiveRt {
    let mut rt = live(Theme::Dark, vec![frame("f1", name, 600.0, 400.0)]);
    select(&mut rt, &["f1"]);
    rt
}

fn plan(rt: &LiveRt) -> String {
    let all = rt.elements();
    let parent = all
        .iter()
        .position(|e| e.key.as_deref() == Some("export-plan"))
        .expect("the plan");
    all.iter()
        .find(|e| e.parent == Some(parent) && e.text.is_some())
        .and_then(|e| e.text.clone())
        .expect("its text")
}

#[test]
fn a_name_with_a_right_to_left_override_and_a_zero_width_space_is_a_clean_file_name_in_the_plan() {
    let rt = shown("Hero\u{202e}\u{200b} Frame");
    assert_eq!(plan(&rt), "Hero Frame.png · 600 × 400 px");
    for text in all_text(&rt) {
        assert!(!text.contains(HIDDEN), "a hidden character in {text:?}");
    }
}

#[test]
fn a_name_of_hidden_characters_alone_falls_back_to_the_id_and_a_device_name_is_made_an_ordinary_one()
 {
    let rt = shown("\u{200b}\u{2800}\u{202e}");
    assert_eq!(plan(&rt), "f1.png · 600 × 400 px", "the node's id");
    let rt = shown("CON");
    assert_eq!(
        plan(&rt),
        "CON-.png · 600 × 400 px",
        "a device name takes a hyphen"
    );
    let rt = shown("a/b\\c:d*e");
    assert_eq!(
        plan(&rt),
        "a-b-c-d-e.png · 600 × 400 px",
        "what a file system refuses"
    );
}

#[test]
fn the_longest_name_a_file_holds_is_cut_to_a_stem_of_80_characters_by_the_app_layer() {
    let rt = shown(&"W".repeat(256));
    assert_eq!(
        plan(&rt),
        format!("{}.png · 600 × 400 px", "W".repeat(80)),
        "the stem is cut by the app layer, not by the view"
    );
}
