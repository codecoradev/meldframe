//! The words check the views lean on: a whole word or its plural, in any case, in a text or a name of the tree, and not a part of a word.

use meldframe_ui_rune::bound::Theme;
use meldframe_ui_rune::gallery::words::{assert_none_avoided, holds, visible_words};
use meldframe_ui_rune::gallery::{Gallery, Kind, Six, runtime};

#[test]
fn a_word_is_held_whole_or_as_its_plural_in_any_case_and_never_as_a_part() {
    assert!(holds("Ask your team", "team"));
    assert!(holds("TEAMS of agents", "team"));
    assert!(holds("the team's file", "team"));
    assert!(!holds("a steamy room", "team"));
    assert!(!holds("teamwork", "team"));
    assert!(!holds("", "team"));
}

#[test]
fn the_words_of_a_window_are_its_texts_labels_and_descriptions_and_the_check_fails_on_an_avoided_one()
 {
    let rt = runtime(Gallery::new(Kind::Dialog, Six::Default, Theme::Dark));
    let words = visible_words(&rt);
    // The scene is a confirm dialog: its title, its description and its buttons are all there.
    assert!(words.iter().any(|w| w.contains("Delete")), "{words:?}");
    assert!(words.len() >= 4, "{words:?}");
    assert_none_avoided(&["teamwork"], words.iter().map(String::as_str));
    let failed = std::panic::catch_unwind(|| {
        assert_none_avoided(&["delete"], ["Delete this frame?"]);
    });
    assert!(failed.is_err(), "an avoided word is found");
}

/// A text is drawn, and a description and a label are heard by a reader and not drawn: the three are words of the window, and only
/// reading each finds a word that is in it.
#[test]
fn a_label_and_a_description_that_are_not_drawn_are_words_of_the_window() {
    use rune::{Cx, El, Env, Runtime, col, text};
    fn page(_: &(), _: &mut Cx<()>) -> El {
        col()
            .label("Only a reader hears this label")
            .description("Only a reader hears this description")
            .child(text("Drawn words"))
    }
    let mut rt = Runtime::new((), page, (200.0, 100.0), Env::new(true, 1.0));
    rt.frame(0.0);
    let words = visible_words(&rt);
    assert!(words.iter().any(|w| w == "Drawn words"), "{words:?}");
    assert!(words.iter().any(|w| w.contains("this label")), "{words:?}");
    assert!(
        words.iter().any(|w| w.contains("this description")),
        "{words:?}"
    );
}
