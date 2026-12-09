//! The caps on the headers a new batch may make.

use meldframe_activity::{MAX_PER_ACTOR, MAX_PER_FILE, MAX_PER_WORKSPACE};

/// The caps on the headers a new batch may make. The default is the constants of `meldframe-activity`; a test builds
/// a store with small ones.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Caps {
    pub per_actor: usize,
    pub per_file: usize,
    pub per_workspace: usize,
}

impl Default for Caps {
    fn default() -> Self {
        Caps {
            per_actor: MAX_PER_ACTOR,
            per_file: MAX_PER_FILE,
            per_workspace: MAX_PER_WORKSPACE,
        }
    }
}
