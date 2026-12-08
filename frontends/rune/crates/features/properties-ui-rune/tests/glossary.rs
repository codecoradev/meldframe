//! The words of the grid parts of the panel against the `_Avoid_` terms of `GLOSSARY.md` (`meldframe_ui_rune::gallery::glossary` reads
//! them from the glossary; Grid, Track and Cell are its words and `layout grid`, `strip` and `grid area` stay out): every text, label and
//! description of the states that have a grid golden, in both themes, and a check that the scan finds the grid words. What this does
//! not reach: a word that only a state no test draws would put on the screen.

mod common;

use common::{GRID_FILE, nodes, window};
use meldframe_ui_rune::bound::Theme;
use meldframe_ui_rune::gallery::glossary::assert_none_avoided;
use meldframe_ui_rune::gallery::words::visible_words;

#[test]
fn no_text_of_a_grid_state_is_a_term_the_glossary_avoids() {
    let mut seen = 0;
    for theme in [Theme::Dark, Theme::Light] {
        for select in [
            "cards", "bare", "between", "kid", "placed", "stretch", "stray",
        ] {
            let rt = window(nodes(GRID_FILE), &[select], theme);
            let words = visible_words(&rt);
            assert!(!words.is_empty(), "{select} drew no words");
            seen += words.len();
            assert_none_avoided(words.iter().map(String::as_str), &[]);
        }
    }
    assert!(seen > 300, "the scan found the words of the states: {seen}");
}

#[test]
fn the_grid_words_are_found_by_the_scan_so_it_is_not_blind() {
    let words = visible_words(&window(nodes(GRID_FILE), &["cards"], Theme::Dark));
    for word in ["Grid", "Columns", "Rows", "Add column", "Add row"] {
        assert!(
            words.iter().any(|w| w == word),
            "{word} is not among the words drawn"
        );
    }
    let words = visible_words(&window(nodes(GRID_FILE), &["placed"], Theme::Dark));
    assert!(words.iter().any(|w| w == "Cell"), "the Cell section");
}
