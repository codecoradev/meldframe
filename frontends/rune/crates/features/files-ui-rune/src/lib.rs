//! The file list page of the Rune front end (ADR-0029, slice 2): the workspace's files as rows to open, rename and delete, a Create file
//! button, and the question before a delete. It is the page the Rune page opens when it is given no file, and the one the File menu's
//! Files entry returns to; it draws what `AppState::files` says.
//!
//! The crate holds no state of the product and no rule (U2). Which rows there are and in which order, the page of the list and the one
//! after it, whether a title is acceptable (it is trimmed, an empty one clears it, one the server would refuse is refused before it is
//! sent), which row is being renamed, the question that must come before a delete (a delete is sent by nothing else), the refusals and
//! the note that the file the editor had open is gone ("This file was deleted.", "This file changed under you; its history restarted.") are `meldframe-app-files`'s.
//! A press is an [`Out`]: an `Action::Files` for the app layer ([`Out::action`]). The texts that come from the server (a title, an id)
//! were made safe and capped once where they enter the app layer (rule U9), so nothing here cleans a text; every element that shows one
//! breaks it anywhere, so a long unbroken title stays in its box. A refusal is told by its code and never by the server's sentence
//! ([`WORDS`]).
//!
//! The draft of the title being edited is the one thing the host keeps ([`FilesUi`], the shell's `TextEdit`): Return or leaving the
//! field sends the text as typed, Escape cancels, and the host calls [`FilesUi::sync`] after every dispatch. The page is drawn in place
//! of the editor while `FilesState::shown`, and the question is mounted in the layer above it ([`delete_dialog`]).

/// Test support: the keys the page gives its parts, which the tests ask the tree for. Not an interface for a host.
#[doc(hidden)]
pub mod keys;
mod page;
mod question;
mod row;
mod ui;
mod words;

pub use page::files_page;
pub use question::delete_dialog;
pub use ui::{FilesUi, Out, Props, Send};
pub use words::{EMPTY, GENERAL, HEADING, LOADING, WORDS, failed_words, gone_words};
