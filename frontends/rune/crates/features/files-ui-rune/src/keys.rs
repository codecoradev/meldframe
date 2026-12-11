//! The keys of the parts of the page, which the tests ask the tree for. The keys of a row are made from the file id (which the app layer
//! made safe to show), never from the row's place, so a row that moves keeps its focus.

/// The page, its title and its Create file button.
pub const PAGE: &str = "files-page";
pub const TITLE: &str = "files-title";
pub const CREATE: &str = "files-create";
/// Reads the list again: the page asks the server once, and a file another person or an agent made shows only after it.
pub const REFRESH: &str = "files-refresh";
/// The status region: the note that the open file is gone, and the line a refusal says.
pub const STATUS: &str = "files-status";
pub const GONE: &str = "files-gone";
pub const REFUSAL: &str = "files-refusal";
pub const DISMISS: &str = "files-dismiss";
/// The words and buttons of a list that is loading, failed or empty.
pub const LOADING: &str = "files-loading";
pub const FAILED: &str = "files-failed";
pub const TRY_AGAIN: &str = "files-try-again";
pub const EMPTY: &str = "files-empty";
pub const EMPTY_CREATE: &str = "files-empty-create";
pub const LIST: &str = "files-list";
pub const MORE: &str = "files-more";
/// The field of the title being edited (there is one at a time).
pub const TITLE_FIELD: &str = "file-title";
/// The question before a delete, and its buttons.
pub const QUESTION: &str = "delete-file";
pub const QUESTION_YES: &str = "delete-file-yes";
pub const QUESTION_CANCEL: &str = "delete-file-cancel";

/// The key of a part of a row: `kind` is `row`, `name`, `meta`, `open`, `rename` or `delete`.
pub fn row(kind: &str, id: &str) -> String {
    format!("file-{kind}-{id}")
}
