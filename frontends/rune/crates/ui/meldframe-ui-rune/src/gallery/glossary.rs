//! The terms `GLOSSARY.md` says to avoid, read from it at test time, so that a view's words check follows the glossary and not a list
//! that drifts from it.
//!
//! The terms are the `_Avoid_:` lines of the glossary, which this crate embeds, so a term added there is scanned at once. A few are
//! everyday words that a label has reason to say (`set`, `rule`, `save`, "style sheet"): they are listed in [`EVERYDAY`], each with its
//! reason, and are not scanned. A name the glossary defines is not scanned either, whichever entry lists it as avoided (`File` is in the
//! line of `Project`, and a Project is not a File). `crate::gallery::words::holds` keeps the glossary's two own exceptions out of a text
//! (the agent tool `import_tokens`, where "token" names the source of an import, and the CSS at-rule `@theme`).
//!
//! A view that has reason to say one of the scanned words (an everyday sense of it that the glossary does not list) passes it to
//! [`assert_none_avoided`] as allowed, with the reason in a comment at the call.

use super::words;

/// The glossary, as the repository has it.
const GLOSSARY: &str = include_str!("../../../../../../../GLOSSARY.md");

/// Avoided terms that a label may say in their everyday sense, and why they are not scanned. Each is a term of the glossary (a test
/// checks it), so one that leaves the glossary stops being listed here.
pub const EVERYDAY: &[(&str, &str)] = &[
    (
        "set",
        "the verb, as in \"set a value\"; Collection's avoided word is the noun",
    ),
    ("sheet", "\"style sheet\" is what a CSS text is called"),
    (
        "style",
        "\"style sheet\"; Variable's avoided word is the noun for a variable",
    ),
    (
        "rule",
        "a CSS rule is a rule; Policy's avoided word is for a policy",
    ),
    (
        "undo",
        "the glossary: undo is the word for a person's own changes, and a Revert is the other thing",
    ),
    (
        "save",
        "the verb of a field's Save button; Checkpoint's avoided word is for a checkpoint",
    ),
];

/// Every term of the glossary's `_Avoid_:` lines, lower case: what is in brackets and the clauses that explain a term are dropped.
pub fn terms() -> Vec<String> {
    let mut out = Vec::new();
    for line in GLOSSARY.lines() {
        let Some(rest) = line.strip_prefix("_Avoid_:") else {
            continue;
        };
        let mut plain = String::new();
        let mut depth = 0;
        for c in rest.chars() {
            match c {
                '(' => depth += 1,
                ')' => depth -= 1,
                _ if depth == 0 => plain.push(c),
                _ => {}
            }
        }
        for part in plain.split([',', ';']) {
            let part = part.trim().trim_start_matches("and ").trim();
            if part.is_empty() || part.contains("which is") || part.starts_with("**") {
                continue;
            }
            let term = part.to_lowercase();
            if !out.contains(&term) {
                out.push(term);
            }
        }
    }
    out
}

/// The names the glossary defines (`**File**:`), lower case.
pub fn defined() -> Vec<String> {
    GLOSSARY
        .lines()
        .filter_map(|l| l.strip_prefix("**")?.strip_suffix("**:"))
        .map(str::to_lowercase)
        .collect()
}

/// The terms a scan looks for: [`terms`] but the [`EVERYDAY`] ones and the [`defined`] ones.
pub fn scanned() -> Vec<String> {
    let defined = defined();
    terms()
        .into_iter()
        .filter(|t| !EVERYDAY.iter().any(|(e, _)| e == t) && !defined.contains(t))
        .collect()
}

/// Fail on the first scanned term that `words` holds, except the terms of `allow`.
#[track_caller]
pub fn assert_none_avoided<'a>(words: impl IntoIterator<Item = &'a str>, allow: &[&str]) {
    let terms = scanned();
    let terms: Vec<&str> = terms
        .iter()
        .map(String::as_str)
        .filter(|t| !allow.contains(t))
        .collect();
    words::assert_none_avoided(&terms, words);
}
