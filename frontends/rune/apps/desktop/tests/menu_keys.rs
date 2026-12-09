//! The menus of the editor root and the key that opens the palette (E8.3.12): the web page does not send Control or Command and K
//! while a menu is open, and the app layer cannot know a menu (its open state is the component library's), so the shell asks where
//! the focus is. The list of menus it asks about (`keys::MENUS`) is written by hand, so this file fails for a menu that a feature crate
//! builds and the list does not name. Headless on Linux; the behaviour through the window is `parity_palette.rs`.

use meldframe_desktop::keys::MENUS;
use std::path::{Path, PathBuf};

/// The Rust sources of the crates that draw the editor's panels (their `src`, not their tests).
fn sources(dir: &Path, out: &mut Vec<PathBuf>) {
    for entry in std::fs::read_dir(dir).expect("a directory") {
        let path = entry.expect("an entry").path();
        if path.is_dir() {
            sources(&path, out);
        } else if path.extension().is_some_and(|e| e == "rs") {
            out.push(path);
        }
    }
}

#[test]
fn every_menu_a_panel_builds_is_in_the_list_the_shell_asks_the_focus_about() {
    let features = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../crates/features");
    let mut files = Vec::new();
    for krate in std::fs::read_dir(&features).expect("the feature crates") {
        let src = krate.expect("a crate").path().join("src");
        if src.is_dir() {
            sources(&src, &mut files);
        }
    }
    assert!(!files.is_empty(), "the scan found no source");
    // A menu is made with `Menu::new(` of the kit's controls; the kit's own call is `rune_kit::Menu::new(` and is not a panel's.
    let built: usize = files
        .iter()
        .map(|f| {
            std::fs::read_to_string(f)
                .expect("a source")
                .lines()
                .filter(|l| !l.trim_start().starts_with("//"))
                .filter(|l| l.contains("Menu::new(") && !l.contains("rune_kit::Menu::new("))
                .count()
        })
        .sum();
    assert!(built > 0, "the scan found no menu: has the call changed?");
    assert_eq!(
        built,
        MENUS.len(),
        "a panel builds {built} menus and `keys::MENUS` names {}: add the key of the new menu to the list, or the palette opens over it",
        MENUS.len()
    );
}
