//! The words tables: every code the screens have words for is a code of `docs/error-codes.md` (or one of the app layer's own refusals),
//! a code they have none for gets the general sentence, and no sentence repeats a code.

use access_ui_rune::{GENERAL, WORDS, kind_words, refusal_words, when};

/// The app layer's own refusals of the access screens (`meldframe-app-access`), which are not API codes.
const APP: [&str; 5] = [
    "not_signed_in",
    "not_found",
    "busy",
    "not_allowed",
    "expired",
];

#[test]
fn every_code_with_words_is_a_documented_code_or_one_of_the_apps() {
    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../../..");
    let docs =
        std::fs::read_to_string(root.join("docs/error-codes.md")).expect("docs/error-codes.md");
    for (code, _) in WORDS {
        assert!(
            APP.contains(code) || docs.contains(code),
            "{code} is not in docs/error-codes.md"
        );
    }
}

#[test]
fn an_unknown_code_gets_the_general_sentence_and_no_sentence_names_a_code() {
    assert_eq!(refusal_words("something_new"), GENERAL);
    assert_eq!(refusal_words(""), GENERAL);
    for (code, words) in WORDS {
        assert!(!words.contains(code), "{words}");
        assert!(!words.contains('_'), "{words}");
        assert_ne!(*words, GENERAL, "{code} has words of its own");
    }
}

#[test]
fn a_time_is_read_as_a_date_and_a_clock_in_the_zone_it_is_given() {
    assert_eq!(when(1_700_000_000_000, 0), "2023-11-14 22:13 UTC");
    assert_ne!(when(1_700_000_000_000, 60), when(1_700_000_000_000, 0));
}

#[test]
fn a_kind_of_change_is_said_in_words() {
    assert_eq!(kind_words("remove_node"), "Delete");
    assert_eq!(kind_words("remove_file"), "Delete a file");
    assert_eq!(kind_words("update_node"), "update node");
}
