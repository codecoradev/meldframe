//! Test support for the views: the words a window holds, and the check that none of them is a word `GLOSSARY.md` avoids. A view crate
//! keeps its own list of the `_Avoid_` words that could come up in its text (an everyday word the glossary avoids for one thing, such as
//! `save` for a checkpoint, is the right word elsewhere, so there is no one list); the matching and the reading of the tree are here once.

use rune::Runtime;

/// Whether `words` holds `avoided`, or its plural, as a whole word, in any case (`steam` does not hold `team`, `Teams` does).
pub fn holds(words: &str, avoided: &str) -> bool {
    words
        .to_lowercase()
        .split(|c: char| !c.is_alphabetic())
        .any(|w| w == avoided || w.strip_suffix('s') == Some(avoided))
}

/// Every text, label and description of the tree of a window, which is what a person or a screen reader is given as words: not the
/// keys and not the paths, which are made from ids and are no words of the view.
pub fn visible_words<S>(rt: &Runtime<S>) -> Vec<String> {
    let mut out = Vec::new();
    for e in rt.elements() {
        out.extend([e.text, e.label, e.description].into_iter().flatten());
    }
    out
}

/// Fail, naming it, on the first of `avoided` (in lower case) that any of `words` holds.
#[track_caller]
pub fn assert_none_avoided<'a>(avoided: &[&str], words: impl IntoIterator<Item = &'a str>) {
    for w in words {
        for a in avoided {
            assert!(!holds(w, a), "{a} in {w:?}");
        }
    }
}
