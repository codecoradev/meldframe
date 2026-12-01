//! Test support for the views: the words a window holds, and the check that none of them is a word `GLOSSARY.md` avoids. A view crate
//! may keep its own list of the `_Avoid_` words that could come up in its text (an everyday word the glossary avoids for one thing,
//! such as `save` for a checkpoint, is the right word elsewhere) or ask `gallery::glossary` (behind the `glossary-scan` feature) for the terms of the glossary
//! itself, with the everyday ones left out; the matching and the reading of the tree are here once.

use rune::Runtime;

/// Whether `words` holds `avoided`, or its plural, as a whole word, in any case (`steam` does not hold `team`, `Teams` does), and a
/// term of several words (`view model`) as those words in a row. The glossary's own exceptions are not the avoided word: the agent tool
/// `import_tokens` (where "token" names the source of an import), the CSS at-rule `@theme` and the CSS attribute `data-theme`, which
/// are CSS that a text names and not a Mode.
pub fn holds(words: &str, avoided: &str) -> bool {
    let lower = words
        .to_lowercase()
        .replace("import_tokens", " ")
        .replace("@theme", " ")
        .replace("data-theme", " ");
    let found: Vec<&str> = lower
        .split(|c: char| !c.is_alphabetic())
        .filter(|w| !w.is_empty())
        .collect();
    let term: Vec<&str> = avoided
        .split(|c: char| !c.is_alphabetic())
        .filter(|w| !w.is_empty())
        .collect();
    !term.is_empty()
        && found.windows(term.len()).any(|w| {
            w.iter().zip(&term).enumerate().all(|(i, (a, b))| {
                a == b || (i + 1 == term.len() && a.strip_suffix('s') == Some(*b))
            })
        })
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
