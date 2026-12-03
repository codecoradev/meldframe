//! The words of the banners against the `_Avoid_` terms of `GLOSSARY.md` (`meldframe_ui_rune::gallery::glossary` reads them from the
//! glossary): every text, label and description of every state that has a golden. What this does not reach: a word that only a state
//! no test draws would put on the screen.

mod common;

use common::live::layer_states;
use meldframe_ui_rune::bound::Theme;
use meldframe_ui_rune::gallery::glossary::assert_none_avoided;
use meldframe_ui_rune::gallery::words::visible_words;

#[test]
fn no_text_of_any_state_with_a_golden_is_a_term_the_glossary_avoids() {
    let mut seen = 0;
    for (name, rt) in layer_states(Theme::Dark) {
        let words = visible_words(&rt);
        assert!(
            name.starts_with("nothing-to-say") == words.is_empty(),
            "{name}: {words:?}"
        );
        seen += words.len();
        assert_none_avoided(words.iter().map(String::as_str), &[]);
    }
    assert!(seen > 12, "the scan found the words of the states: {seen}");
}
