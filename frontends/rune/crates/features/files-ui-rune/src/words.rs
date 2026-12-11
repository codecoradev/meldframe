//! The words of the file list page that the app layer does not hold: what a refusal says, why a list could not be read, and the notes
//! about a file that is gone.
//!
//! The server sends a stable code and a sentence for a developer (`docs/error-codes.md`); only the code is read (it was made a short safe
//! word by the app layer), so every sentence on the page is this file's, and a code it has no words for gets the general sentence. Each
//! sentence says what happened to the change, as the error pages of the editor do.

use meldframe_app::FileGone;

/// The sentence for a code that has no words of its own.
pub const GENERAL: &str = "That did not work. Nothing was changed. Try again.";

/// The words for the codes of the file routes (`docs/error-codes.md`) and of the app layer's own refusals (`meldframe-app-files`:
/// `not_allowed`, `busy`, `not_found` and `invalid`; `invalid_id` is the general sentence).
pub const WORDS: &[(&str, &str)] = &[
    (
        "invalid",
        "That title cannot be used. A title is one line of at most 128 characters. Nothing was changed.",
    ),
    (
        "not_found",
        "That file is no longer listed. Nothing was changed.",
    ),
    (
        "file_exists",
        "A file with that id exists already. Nothing was changed.",
    ),
    (
        "files_full",
        "This workspace holds as many files as it may. Delete one you no longer need, then try again.",
    ),
    (
        "forbidden",
        "You may not do that here. Nothing was changed.",
    ),
    (
        "quota_ops_per_minute",
        "Too many changes this minute. Nothing was changed. Wait a moment and try again.",
    ),
    (
        "rate_limited",
        "Too many tries. Nothing was changed. Wait a moment and try again.",
    ),
    (
        "request_timeout",
        "It took too long to arrive. Nothing was changed. Try again.",
    ),
    (
        "unavailable",
        "The server could not do that right now. Nothing was changed. Try again in a moment.",
    ),
    (
        "unauthenticated",
        "You are signed out. Nothing was changed. Sign in again.",
    ),
    (
        "busy",
        "Wait for the last answer first. Nothing was changed.",
    ),
    (
        "not_allowed",
        "That is not possible any more. Nothing was changed.",
    ),
];

/// What the page says when the list could not be read: the signed-out words for a `401`, and one sentence for everything else.
pub fn failed_words(code: &str) -> &'static str {
    match code {
        "unauthenticated" => meldframe_ui_rune::words::words_for(WORDS, code, GENERAL),
        _ => "The files could not be loaded. Try again.",
    }
}

/// The note above the list when the file the editor had open is gone. The words for a restart are true of both ways it comes: a file
/// made again under the id, and a file that was deleted with ops and heard of from the polling fallback, which can only say that
/// the history restarted (a marker), never why.
pub fn gone_words(gone: FileGone) -> &'static str {
    match gone {
        FileGone::Deleted => "This file was deleted.",
        FileGone::Replaced => "This file changed under you; its history restarted.",
    }
}

/// What a page that waits for the first read says.
pub const LOADING: &str = "Loading files\u{2026}";

/// The empty list, for a workspace with no file.
pub const EMPTY: &str = "No files yet.";

/// The title of the page.
pub const HEADING: &str = "Files";
