//! A golden of the element tree of every state of the panel (`common/states.rs`) in both themes, in the `meldframe-kit/1` shape the kit's
//! gallery dumps, byte for byte and the same across two runs. `MELDFRAME_UPDATE_GOLDEN=1` writes them; the change is then read in the diff.
//!
//! What a golden proves: the structure, the keys, the names and roles, the rectangles, the fills and inks, and the accessibility tree. What it
//! does not: how a focus or a disabled control looks (the ring is an outline and the dimming a layer opacity, and neither is in the dump).

mod common;

use common::states::states;
use meldframe_ui_rune::bound::Theme;
use meldframe_ui_rune::gallery::dump;
use std::path::PathBuf;

fn text(rt: &common::Rt) -> String {
    let mut text = serde_json::to_string_pretty(&dump(rt)).expect("json");
    text.push('\n');
    text
}

#[test]
fn every_state_in_both_themes_is_a_golden_that_is_stable_across_two_runs() {
    let mut seen = 0;
    for theme in Theme::ALL {
        let (first, second) = (states(theme), states(theme));
        for ((name, a), (_, b)) in first.iter().zip(&second) {
            let (a, b) = (text(a), text(b));
            assert!(a == b, "{name}: two runs give the same bytes");
            let file = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
                .join("tests/golden")
                .join(format!("{name}.json"));
            if std::env::var_os("MELDFRAME_UPDATE_GOLDEN").is_some() {
                std::fs::create_dir_all(file.parent().unwrap()).expect("the directory");
                std::fs::write(&file, &a).expect("the golden is written");
            } else {
                let want = std::fs::read_to_string(&file).unwrap_or_else(|e| {
                    panic!(
                        "{}: {e}; MELDFRAME_UPDATE_GOLDEN=1 writes it",
                        file.display()
                    )
                });
                assert!(
                    want == a,
                    "{name} differs from its golden; MELDFRAME_UPDATE_GOLDEN=1 writes it, and the diff says what changed"
                );
            }
            seen += 1;
        }
    }
    assert_eq!(seen, 26, "thirteen states in two themes");
}
