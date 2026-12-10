//! The rules of the file list that every adapter and every transport share: the limits, the title, the page size and the cursor.

use crate::FileError;
use meldframe_text::{file_name, plain};

/// The most files a workspace may hold (ADR-0029). Counted from the file rows; the first op on a new name counts too.
pub const MAX_FILES_PER_WORKSPACE: usize = 500;
/// The longest title, in characters.
pub const MAX_TITLE_CHARS: usize = 128;
/// The longest title, in bytes (the column holds at most this many characters; the bytes bound the text a request carries).
pub const MAX_TITLE_BYTES: usize = 512;
/// The most items a page holds.
pub const MAX_PAGE: usize = 100;
/// The items of a page when the caller names no size.
pub const DEFAULT_PAGE: usize = 50;

/// A file title: the text a person sees beside the id. It is refused, never cleaned: not empty or blank, at most
/// [`MAX_TITLE_CHARS`] characters and [`MAX_TITLE_BYTES`] bytes, no control or hidden character (a line break
/// included) and no long run of combining marks (the rule of `meldframe_text::plain`).
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct Title(String);

impl Title {
    pub fn parse(text: &str) -> Result<Title, FileError> {
        if text.trim().is_empty() {
            return Err(FileError::Invalid("a title may not be blank".into()));
        }
        plain(text, MAX_TITLE_CHARS, MAX_TITLE_BYTES)
            .map_err(|e| FileError::Invalid(format!("the title {e}")))?;
        Ok(Title(text.to_owned()))
    }

    pub fn as_str(&self) -> &str {
        &self.0
    }
}

/// The size of a page: the caller's, held to `1..=MAX_PAGE`, or [`DEFAULT_PAGE`] when there is none.
pub fn page_limit(asked: Option<usize>) -> usize {
    asked.map_or(DEFAULT_PAGE, |n| n.clamp(1, MAX_PAGE))
}

/// Where a page ends: the creation time (milliseconds) and the id of the last file it listed. The next page holds the
/// files that sort after it, newest first, so it does not depend on which files were made or removed meanwhile.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Cursor {
    pub created_ms: u64,
    pub id: String,
}

impl Cursor {
    /// The text a client hands back. It means nothing to the client.
    pub fn encode(&self) -> String {
        format!("{}:{}", self.created_ms, self.id)
    }

    /// Read what [`Cursor::encode`] wrote; anything else is `invalid`.
    pub fn parse(text: &str) -> Result<Cursor, FileError> {
        let bad = || FileError::Invalid("the cursor is not one this server gave".into());
        let (ms, id) = text.split_once(':').ok_or_else(bad)?;
        let canonical = !ms.is_empty()
            && ms.len() <= 15
            && ms.bytes().all(|b| b.is_ascii_digit())
            && (ms == "0" || !ms.starts_with('0'));
        let created_ms = canonical
            .then(|| ms.parse::<u64>().ok())
            .flatten()
            .ok_or_else(bad)?;
        file_name(id).map_err(|_| bad())?;
        if id.contains(['/', '\\']) {
            return Err(bad());
        }
        Ok(Cursor {
            created_ms,
            id: id.to_owned(),
        })
    }
}
