//! The status line of the panel: what the last refusal, revert or restore says, and which words a code gets by what the person asked for last.
//!
//! The words are the web copy's (`packages/web-activity/src/view.ts`); `forbidden` means one thing for a review and another for a
//! checkpoint. Pure, and no rule of the product: whether a request was refused is the app layer's (`Event::Refused`). A code with no words here is
//! left to the page's toast: the panel never prints a raw code.

use crate::words::plural;
use meldframe_app_model::Event;

/// The tone of a line of the status region.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Tone {
    Info,
    Warning,
}

/// A line the panel's status region says.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Message {
    pub tone: Tone,
    pub text: String,
}

/// The codes a refusal of the app layer or the server can come with, and their words: a test reads the Rust sources of the app
/// layer for the codes, so a code added there without words is seen. A code with none is left to the page's toast: the panel never
/// prints a raw code.
const REFUSALS: &[(&str, &str)] = &[
    (
        "forbidden",
        "You may not accept or flag batches in this file.",
    ),
    (
        "unknown_batch",
        "That batch is older than this page: it cannot be shown or reverted here.",
    ),
    (
        "no_batch_number",
        "A batch with no number cannot be reviewed.",
    ),
    (
        "nothing_to_revert",
        "Nothing to revert: every field that batch wrote was written again since, or it was reverted already.",
    ),
    (
        "batch_incomplete",
        "This page does not hold every change of that batch, so it cannot be reverted here.",
    ),
    (
        "log_mismatch",
        "This page's record of the file no longer fits the server's. Reload the page, then try again.",
    ),
    (
        "nothing_to_restore",
        "The file is already as that checkpoint has it.",
    ),
    ("unknown_checkpoint", "That checkpoint no longer exists."),
    (
        "checkpoint_full",
        "This file already holds as many checkpoints as it keeps of that kind, so none was made.",
    ),
    (
        "key_reused",
        "The server already has a different checkpoint under that key. Try again.",
    ),
    (
        "checkpoint_failed",
        "The server could not make the checkpoint that goes first, so nothing was changed. Try again.",
    ),
    (
        "checkpoint_pending",
        "A revert or a restore is still waiting for its checkpoint.",
    ),
    (
        "too_far",
        "That checkpoint is further back than the server can work out, so it cannot be restored.",
    ),
    ("limit", "That is more than there can be."),
    ("not_found", "The server has no such batch."),
    ("invalid", "The server did not take that review state."),
    ("rate_limited", "Too fast: wait a moment and try again."),
    (
        "unavailable",
        "The server could not be reached. Try again in a moment.",
    ),
];

/// The codes that mean something else in a checkpoint request than in a review.
const CHECKPOINT_REFUSALS: &[(&str, &str)] = &[
    (
        "forbidden",
        "You may not make or restore checkpoints in this file.",
    ),
    (
        "invalid",
        "That label cannot be used: a label is one line of plain text, at most 128 characters.",
    ),
    ("not_found", "That checkpoint is no longer on the server."),
];

/// Every code the panel has words for, in either table (a code of both is listed twice), so that a test can read the words of the codes
/// that only the server sends (`rate_limited`, `unavailable`) and not only the ones the app layer's sources name. Test support, not an
/// interface for a host.
#[doc(hidden)]
pub fn refusal_codes() -> impl Iterator<Item = &'static str> {
    REFUSALS
        .iter()
        .chain(CHECKPOINT_REFUSALS)
        .map(|(code, _)| *code)
}

/// What the person asked for last, which decides the words of a refusal.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum About {
    #[default]
    Other,
    Checkpoint,
}

/// The words for a code, for a request about `about`.
pub fn refusal_words(code: &str, about: About) -> Option<&'static str> {
    let find =
        |table: &'static [(&str, &str)]| table.iter().find(|(c, _)| *c == code).map(|(_, w)| *w);
    match about {
        About::Checkpoint => find(CHECKPOINT_REFUSALS).or_else(|| find(REFUSALS)),
        About::Other => find(REFUSALS),
    }
}

/// The last thing the panel should say about the events of one dispatch (a refusal, a revert, a restore), or none.
pub fn message_for(events: &[Event], about: About) -> Option<Message> {
    for e in events.iter().rev() {
        match e {
            Event::Refused { code } => {
                if let Some(text) = refusal_words(code, about) {
                    return Some(Message {
                        tone: Tone::Warning,
                        text: text.to_owned(),
                    });
                }
            }
            Event::Reverted { requested, skipped } => {
                let left = if skipped.is_empty() {
                    String::new()
                } else {
                    format!(
                        ", {} left as they are",
                        plural(skipped.len(), "part", "parts")
                    )
                };
                return Some(Message {
                    tone: Tone::Info,
                    text: format!(
                        "Reverted: {} sent{left}. One undo takes them back.",
                        plural(*requested, "change", "changes")
                    ),
                });
            }
            Event::Restored { requested, .. } => {
                return Some(Message {
                    tone: Tone::Info,
                    text: format!(
                        "Restored: {} sent. One undo takes them back.",
                        plural(*requested, "change", "changes")
                    ),
                });
            }
            _ => {}
        }
    }
    None
}
