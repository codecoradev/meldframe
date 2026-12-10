//! The file list page: the rows of the workspace's files and the state around them (ADR-0029, slice 2). The rules are
//! `meldframe-app-files`; a front end draws `AppState::files` and sends `Action::Files`.

use serde::{Deserialize, Serialize};
use ts_rs::TS;

/// Why the file that was open is gone: the page shows it above the list.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, TS)]
#[ts(export)]
#[serde(rename_all = "camelCase")]
pub enum FileGone {
    /// The server said the file was deleted (the live socket's `fileDeleted` frame, or its close with the code 4404).
    Deleted,
    /// The server numbers the file above what this client holds, which only happens when the file was deleted and made again under
    /// the same id (ADR-0029, the floor): the client never applies an op of the other file.
    Replaced,
}

/// A file of the list. Every text is safe to show as it is (rule U9).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[ts(export)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct FileRow {
    /// The file id, which never changes (the one every route and socket carries).
    pub id: String,
    /// The file title, when it has one; the page shows the id without it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub title: Option<String>,
    /// The number of the file's last op.
    #[ts(type = "number")]
    pub seq: u64,
    #[ts(type = "number")]
    pub created_at_ms: u64,
    /// When the file's last op was written, or when it was made when it has none.
    #[ts(type = "number")]
    pub updated_at_ms: u64,
    /// This is the file the editor has open (`FilesOp::SetCurrent`).
    pub current: bool,
    /// A rename or a delete of this row is out: it takes no other.
    pub busy: bool,
}

/// The question before a delete: it names the file and waits for `FilesOp::ConfirmDelete`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[ts(export)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct FileQuestion {
    pub id: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub title: Option<String>,
}

/// The file list page: `AppState::files`.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize, TS)]
#[ts(export)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct FilesState {
    /// The page is what the person sees, instead of the editor.
    pub shown: bool,
    /// The first page is being read.
    pub loading: bool,
    /// A list has been read since this app was made (or since a sign-out).
    pub loaded: bool,
    /// A further page is being read.
    pub loading_more: bool,
    /// The server has more files after the rows held.
    pub more: bool,
    /// A create is out.
    pub creating: bool,
    /// The code of the last read that failed; the rows stay as they were.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub error: Option<String>,
    /// The code of the last create, rename or delete that was refused: the page says it in words until `FilesOp::Dismiss`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub refusal: Option<String>,
    /// Newest first, as the server sent them.
    pub rows: Vec<FileRow>,
    /// The id of the row whose title is being edited.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub renaming: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub asking: Option<FileQuestion>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub gone: Option<FileGone>,
    /// The id of the file the editor has open, if the shell said (`FilesOp::SetCurrent`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub current: Option<String>,
    /// Where the next page starts, as the server gave it; it means nothing to a front end.
    #[serde(skip)]
    #[ts(skip)]
    pub cursor: Option<String>,
}
