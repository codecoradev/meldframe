//! The seam of the batch store: what a call asks and answers, and the `BatchStore` trait every adapter implements.

use super::ActivityError;
use meldframe_activity::{Header, NewBatch, Review};

/// What a call says about the note it carried, for the answer: `kept` (stored now), `kept_earlier` (the batch had a
/// note already, and the first non-empty note wins) or `none` (the call carried no note).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum NoteOutcome {
    Kept,
    KeptEarlier,
    None,
}

impl NoteOutcome {
    pub fn as_str(self) -> &'static str {
        match self {
            NoteOutcome::Kept => "kept",
            NoteOutcome::KeptEarlier => "kept_earlier",
            NoteOutcome::None => "none",
        }
    }
}

/// What [`BatchStore::record`] answers: the header as it is now, read back from the store.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Recorded {
    pub header: Header,
    /// Whether this call made the header (took a number).
    pub created: bool,
    /// Whether the header changed (a new one, or a rise, or a note): only then it took a `rev` and has a frame.
    pub changed: bool,
    pub note: NoteOutcome,
    /// How many headers of the file are not `accepted`, as of this call.
    pub unreviewed: u32,
}

/// What [`BatchStore::set_review`] answers.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Reviewed {
    pub header: Header,
    /// False when the state was the one the header had: nothing changed and no `rev` was taken.
    pub changed: bool,
    pub unreviewed: u32,
}

/// Which headers a list call returns: those with `after < n < before` (both exclusive, both optional), the newest
/// `limit` of them, newest first.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Query {
    pub before: Option<u32>,
    pub after: Option<u32>,
    pub limit: usize,
}

/// A page of headers, newest first.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Page {
    pub headers: Vec<Header>,
    /// Whether more headers match the query, older than the last one returned.
    pub has_more: bool,
    /// How many headers of the whole file are not `accepted` (the query does not narrow it).
    pub unreviewed: u32,
}

/// The seam: keep the batch headers. Methods take `&self` and a store is `Sync`: calls run at once, and a number is
/// never given twice. Every method is atomic. Callers check their input first; a store checks it again, so no store
/// holds an unchecked header.
pub trait BatchStore: Send + Sync {
    /// Make the header of `batch` (identity: its actor and key prefix in the file) or update it; see the module text
    /// for what an update changes. Refused with `Full` when a new header would pass a cap.
    fn record(
        &self,
        workspace: &str,
        file: &str,
        batch: &NewBatch,
    ) -> Result<Recorded, ActivityError>;

    /// A page of the file's headers, newest first; a file with none is an empty page, not an error.
    fn list(&self, workspace: &str, file: &str, query: &Query) -> Result<Page, ActivityError>;

    /// Set the review state of batch `n` and who set it and when (`at_ms`, the server clock). Setting the state the
    /// header has changes nothing. Refused with `NotFound` for a number the file does not have.
    fn set_review(
        &self,
        workspace: &str,
        file: &str,
        n: u32,
        state: Review,
        by: &str,
        at_ms: u64,
    ) -> Result<Reviewed, ActivityError>;
}
