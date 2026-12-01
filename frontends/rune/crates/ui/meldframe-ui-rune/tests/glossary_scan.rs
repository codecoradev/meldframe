//! The scan for the glossary's avoided terms (`meldframe_ui_rune::gallery::glossary`), which a view crate uses on its tree: it reads the
//! terms from `GLOSSARY.md`, it finds a whole word and its plural and a phrase, and it keeps the glossary's own exceptions.

use meldframe_ui_rune::gallery::glossary::{
    EVERYDAY, assert_none_avoided, defined, scanned, terms,
};
use meldframe_ui_rune::gallery::words::holds;

#[test]
fn the_terms_are_the_avoid_lines_of_the_glossary() {
    let all = terms();
    for want in [
        "team",
        "document",
        "token",
        "library",
        "theme",
        "skin",
        "reference",
        "link",
        "view model",
        "theme value",
        "rollback",
        "snapshot",
        "permission",
        "notification",
    ] {
        assert!(all.iter().any(|t| t == want), "{want} in {all:?}");
    }
    // What explains a term is not a term.
    for not in [
        "which is a different thing",
        "a layer is how a node is shown in the layers panel",
    ] {
        assert!(!all.iter().any(|t| t == not), "{not} is no term");
    }
    assert!(
        all.iter()
            .all(|t| t == t.trim() && !t.is_empty() && !t.contains('(')),
        "{all:?}"
    );
}

#[test]
fn what_the_scan_leaves_out_is_the_everyday_words_and_the_names_the_glossary_defines_and_nothing_else()
 {
    let all = terms();
    for (word, why) in EVERYDAY {
        assert!(all.iter().any(|t| t == word), "{word} left the glossary");
        assert!(why.len() > 8, "{word}: say why");
    }
    // `File` is the line of `Project` and a name the glossary defines, so a view may say it; `Project` is defined too.
    let defined = defined();
    for name in [
        "file",
        "workspace",
        "project",
        "variable",
        "collection",
        "mode",
    ] {
        assert!(defined.iter().any(|d| d == name), "{name} in {defined:?}");
    }
    let scanned = scanned();
    assert!(all.iter().any(|t| t == "file") && !scanned.iter().any(|t| t == "file"));
    for t in &all {
        let left_out = EVERYDAY.iter().any(|(e, _)| e == t) || defined.contains(t);
        assert_eq!(scanned.contains(t), !left_out, "{t}");
    }
    // A word of `File` does not fail a view, and a plain avoided one still does.
    assert_none_avoided(["Open the file"], &[]);
}

#[test]
fn a_whole_word_a_plural_and_a_phrase_are_found_and_a_part_of_a_word_is_not() {
    assert!(holds("Add a Token", "token"));
    assert!(holds("the tokens of the file", "token"));
    assert!(!holds("a steam engine", "team"));
    assert!(holds("the view model of it", "view model"));
    assert!(!holds("a model of the view", "view model"));
    // The plural is the last word's: view models are held, a plural view and a model are not.
    assert!(holds("many view models", "view model"));
    assert!(!holds("two views model it", "view model"));
    assert!(holds("Use a theme value", "theme value"));
}

#[test]
fn the_glossarys_own_exceptions_are_not_the_avoided_word() {
    assert!(!holds(
        "ask your agent to use the tool import_tokens",
        "token"
    ));
    assert!(!holds("a Tailwind v4 @theme block", "theme"));
    assert!(holds("a theme of colors", "theme"));
    // The attribute a dark rule is written with is CSS and not a Mode.
    assert!(!holds("a rule like [data-theme=dark]", "theme"));
    assert!(holds("a data theme", "theme"));
    assert_none_avoided(
        [
            "Import variables",
            "Mode of appearance",
            "one undo takes it back",
        ],
        &[],
    );
}

#[test]
#[should_panic(expected = "token in")]
fn a_scan_fails_on_an_avoided_term_and_an_allowed_one_passes() {
    assert_none_avoided(["Export tokens"], &[]);
}

#[test]
fn an_allowed_term_is_not_a_failure() {
    assert_none_avoided(["Export tokens"], &["token"]);
}
