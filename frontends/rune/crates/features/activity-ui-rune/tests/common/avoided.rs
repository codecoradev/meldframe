//! The words of `GLOSSARY.md`'s `_Avoid_` lines that could come up in this panel's text, and the check that a text holds none of them.

use rune::Runtime;

/// Workspace (team, organization, account), File (document), Actor (user, author), Lane and Run (session, swimlane), Review (approval,
/// staging), Revert (rollback), Checkpoint (snapshot, save), Op (operation, request, transaction, changeset, mutation, action), Note
/// (comment, annotation, remark, metadata), Agent (bot, assistant), Room (channel), Approval (permission) and the persistent message
/// (notification).
///
/// Not here, and why: `undo`, which the panel says of one's own batch (`One undo takes them back.`, as the glossary allows); `cursor`
/// (Presence), which is the name of an actor in the fixtures (`agent:cursor`) and not a word of the panel, so it would fail on the data
/// and say nothing of the words; and the avoided words that are also everyday words and have no reason to be in a short status line
/// (`fix`, `scope`, `rule`, `device`, `platform`).
pub const AVOIDED: [&str; 28] = [
    "account",
    "team",
    "organization",
    "document",
    "user",
    "author",
    "session",
    "approval",
    "rollback",
    "snapshot",
    "operation",
    "mutation",
    "request",
    "transaction",
    "changeset",
    "metadata",
    "comment",
    "annotation",
    "remark",
    "bot",
    "assistant",
    "swimlane",
    "channel",
    "staging",
    "save",
    "action",
    "permission",
    "notification",
];

/// Whether `words` holds `avoided`, or its plural, as a whole word (`steam` does not hold `team`).
pub fn holds(words: &str, avoided: &str) -> bool {
    words
        .to_lowercase()
        .split(|c: char| !c.is_alphabetic())
        .any(|w| w == avoided || w.strip_suffix('s') == Some(avoided))
}

/// Every text, label and description of the tree, which is what a person or a screen reader is given as words: not the keys and not the
/// paths, which are made from actors and prefixes and are no words of the panel.
pub fn visible_words<S>(rt: &Runtime<S>) -> Vec<String> {
    let mut out = Vec::new();
    for e in rt.elements() {
        out.extend([e.text, e.label, e.description].into_iter().flatten());
    }
    out
}

/// Fail on the first avoided word that `words` holds.
#[track_caller]
pub fn assert_none_avoided<'a>(words: impl IntoIterator<Item = &'a str>) {
    for w in words {
        for avoided in AVOIDED {
            assert!(!holds(w, avoided), "{avoided} in {w:?}");
        }
    }
}
