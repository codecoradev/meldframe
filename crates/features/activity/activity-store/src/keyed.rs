//! The one way an in-memory store forgets a removed file, which both stores of the group share.

use std::collections::HashMap;
use std::sync::{Mutex, PoisonError};

/// Drop what the map holds for `file` of `workspace`, as the cascade of the Postgres schema does when the file's row is deleted;
/// true when it held something.
pub(crate) fn forget<V>(
    map: &Mutex<HashMap<(String, String), V>>,
    workspace: &str,
    file: &str,
) -> bool {
    map.lock()
        .unwrap_or_else(PoisonError::into_inner)
        .remove(&(workspace.to_owned(), file.to_owned()))
        .is_some()
}
