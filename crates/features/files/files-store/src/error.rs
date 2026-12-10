//! Why a call of the file list failed, and the stable codes of the failures.

use crate::MAX_FILES_PER_WORKSPACE;

/// Every stable code a call can fail with. `invalid`, `not_found` and `unavailable` are shared with the other routes.
pub const CODES: [&str; 5] = [
    "invalid",
    "not_found",
    "file_exists",
    "files_full",
    "unavailable",
];

/// Why a call failed. [`FileError::code`] is the stable code.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum FileError {
    /// The input is wrong: a title or a cursor that does not fit its rule.
    Invalid(String),
    /// There is no such file in the workspace (another workspace's is no such file).
    NotFound,
    /// A file of that name already exists.
    Exists,
    /// The workspace holds [`MAX_FILES_PER_WORKSPACE`] files.
    Full,
    /// The store failed.
    Unavailable(String),
}

impl FileError {
    pub fn code(&self) -> &'static str {
        match self {
            FileError::Invalid(_) => "invalid",
            FileError::NotFound => "not_found",
            FileError::Exists => "file_exists",
            FileError::Full => "files_full",
            FileError::Unavailable(_) => "unavailable",
        }
    }

    /// Whether the same call can succeed later unchanged: only when the store failed.
    pub fn retryable(&self) -> bool {
        matches!(self, FileError::Unavailable(_))
    }
}

impl std::fmt::Display for FileError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            FileError::Invalid(why) => write!(f, "{why}"),
            FileError::NotFound => write!(f, "there is no such file in this workspace"),
            FileError::Exists => write!(f, "a file with that name already exists"),
            FileError::Full => write!(
                f,
                "the workspace holds {MAX_FILES_PER_WORKSPACE} files, the most it may; delete one before making another"
            ),
            FileError::Unavailable(_) => write!(f, "the file list is unavailable"),
        }
    }
}

impl std::error::Error for FileError {}
