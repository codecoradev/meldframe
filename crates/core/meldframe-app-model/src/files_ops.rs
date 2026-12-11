//! What a person does on the file list page, what the shell is asked to send and what it hands back (ADR-0029, slice 2).
//!
//! The routes are `GET` and `POST /v1/files`, `PATCH` and `DELETE /v1/files/{file}`. The request side (the path, the body) stays in the
//! shell; the rules and the reading of the answers are `meldframe-app-files`.

use serde::{Deserialize, Serialize};
use ts_rs::TS;

/// A step of the file list page (`Action::Files`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[ts(export)]
#[serde(
    tag = "type",
    rename_all = "camelCase",
    rename_all_fields = "camelCase",
    deny_unknown_fields
)]
pub enum FilesOp {
    /// Show the page and read the first page of the list.
    Show {},
    /// Go back to the editor.
    Hide {},
    /// Read the first page again (the rows of later pages are dropped).
    Refresh {},
    /// Read the next page.
    LoadMore {},
    /// Make a file. With no title the server picks the id and the file has no title.
    Create {
        #[serde(default)]
        #[ts(optional)]
        title: Option<String>,
    },
    /// Edit the title of a row in place.
    StartRename {
        id: String,
    },
    CancelRename {},
    /// Set the title of a file. Text that is empty after trimming, or `None`, clears it; a title the server would refuse is refused here.
    Rename {
        id: String,
        #[serde(default)]
        #[ts(optional)]
        title: Option<String>,
    },
    /// Ask before a delete: it names the file and says nothing was sent.
    AskDelete {
        id: String,
    },
    /// The delete the question named: the only way a delete is sent.
    ConfirmDelete {},
    CancelDelete {},
    /// Open a file: the file that is open already goes back to the editor, any other is the shell's (`FilesRequest::Open`).
    Open {
        id: String,
    },
    /// Take the refusal line away. The note that the file the editor had is gone stays until another file is opened.
    Dismiss {},
    /// The shell says which file the editor has open (none for a page that started on the list).
    SetCurrent {
        #[serde(default)]
        #[ts(optional)]
        id: Option<String>,
    },
    /// The server ended the live stream of the open file because it was deleted (the frame `fileDeleted`, or the socket's close with the
    /// code 4404): the connection stops for good and the page shows that the file is gone.
    Deleted {},
    /// The app layer's own: the open file was made again under the same id (its numbers moved above what this client holds), so it is
    /// not the file this client opened. The page is shown with the other words and the list is read again; the connection is not stopped, the
    /// replica already follows the new file (`App::marker`).
    Replaced {},
    /// The answer of a request (what `Wire::Files` stands for).
    Answered {
        answer: FilesAnswer,
    },
}

/// A request the shell sends for the app. Whatever the answer is, the shell reports it as `Wire::Files`; a request that got no answer
/// at all (the network, a timeout) is reported with `status` 0.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[ts(export)]
#[serde(
    tag = "type",
    rename_all = "camelCase",
    rename_all_fields = "camelCase",
    deny_unknown_fields
)]
pub enum FilesRequest {
    /// `GET /v1/files?limit=50`, with `after` (the cursor the server gave) for a later page. Answered as `FilesAnswer::Page`.
    FetchPage {
        #[serde(default)]
        #[ts(optional)]
        after: Option<String>,
    },
    /// `POST /v1/files` with `{"title": ...}` when there is a title. Answered as `FilesAnswer::Created`.
    Create {
        #[serde(default)]
        #[ts(optional)]
        title: Option<String>,
    },
    /// `PATCH /v1/files/{id}` with `{"title": text | null}`. Answered as `FilesAnswer::Renamed`.
    Rename {
        id: String,
        #[serde(default)]
        #[ts(optional)]
        title: Option<String>,
    },
    /// `DELETE /v1/files/{id}`. Answered as `FilesAnswer::Deleted`.
    Delete { id: String },
    /// Not a request: the shell opens this file (it is not the one that is open). No answer comes back.
    Open { id: String },
}

/// The raw answer of a request: the status and the text as the network gave them, nothing parsed (`Wire::Files`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[ts(export)]
#[serde(
    tag = "route",
    rename_all = "camelCase",
    rename_all_fields = "camelCase",
    deny_unknown_fields
)]
pub enum FilesAnswer {
    /// The answer of `FilesRequest::FetchPage` with this `after`.
    Page {
        #[serde(default)]
        #[ts(optional)]
        after: Option<String>,
        status: u16,
        body: String,
    },
    Created {
        status: u16,
        body: String,
    },
    Renamed {
        id: String,
        status: u16,
        body: String,
    },
    Deleted {
        id: String,
        status: u16,
        body: String,
    },
}
