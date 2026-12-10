//! The file list of a workspace (ADR-0029): which files it holds, what each is called, and how one is made, renamed and removed.
//!
//! - A file is named by workspace and file id (immutable). The list is read from the rows the files already have, so a
//!   file that exists only through its log is listed, and no row is made for a file nobody has written to.
//! - A title is text shown beside the id and changes without moving the file: [`Title::parse`] refuses (never cleans) a bad one.
//! - A workspace holds at most [`MAX_FILES_PER_WORKSPACE`] files, and the first op on a new name counts as a file ([`FileIndex::admits`]).
//! - A page is newest first by `(created, id)` with a keyset [`Cursor`], so a file made between two pages never moves another across the boundary.
//! - Deleting a file removes its log, snapshots, batch headers, checkpoints and critique lists and answers what it freed ([`Removed`]).
//!
//! [`FileIndex`] is the seam: `MemoryFiles` and `PgStore` (in `meldframe-store-pg`) implement it. With the cargo feature `contract`,
//! [`contract`] is the set of cases every adapter passes.

#[cfg(feature = "contract")]
pub mod contract;
#[cfg(feature = "contract")]
mod contract_floor;
mod error;
mod rules;
mod seam;

pub use error::{CODES, FileError};
pub use rules::{
    Cursor, DEFAULT_PAGE, MAX_FILES_PER_WORKSPACE, MAX_PAGE, MAX_TITLE_BYTES, MAX_TITLE_CHARS,
    Title, page_limit,
};
pub use seam::{FileEntry, FileIndex, Page, Removed};
