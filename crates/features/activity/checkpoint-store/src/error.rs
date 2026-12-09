//! Why a call of the checkpoint store failed, and the stable codes of the failures.

use meldframe_activity::checkpoints::Refusal;

/// Every stable code a store call can fail with. `invalid` and `unavailable` are shared with the other tools.
pub const CODES: [&str; 4] = ["invalid", "checkpoint_full", "key_reused", "unavailable"];

/// Why a call failed. [`CheckpointError::code`] is the stable code.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum CheckpointError {
    /// The input is wrong: a key that does not fit its rule.
    Invalid(String),
    /// A `manual` row over its share or its actor's cap; `what` names it.
    Full { limit: usize, what: &'static str },
    /// The key was used by a different request; the number is the first row's.
    KeyReused(u32),
    /// The store failed.
    Unavailable(String),
}

impl CheckpointError {
    pub fn code(&self) -> &'static str {
        match self {
            CheckpointError::Invalid(_) => "invalid",
            CheckpointError::Full { .. } => "checkpoint_full",
            CheckpointError::KeyReused(_) => "key_reused",
            CheckpointError::Unavailable(_) => "unavailable",
        }
    }

    /// Whether the same call can succeed later unchanged: only when the store failed.
    pub fn retryable(&self) -> bool {
        matches!(self, CheckpointError::Unavailable(_))
    }
}

impl std::fmt::Display for CheckpointError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            CheckpointError::Invalid(why) => write!(f, "{why}"),
            CheckpointError::Full { limit, what } => {
                write!(f, "at most {limit} {what}: the limit is reached")
            }
            CheckpointError::KeyReused(n) => {
                write!(f, "this key made checkpoint {n}, a different request")
            }
            CheckpointError::Unavailable(_) => write!(f, "the checkpoint store is unavailable"),
        }
    }
}

impl std::error::Error for CheckpointError {}

impl From<Refusal> for CheckpointError {
    fn from(r: Refusal) -> Self {
        match r {
            Refusal::Full { limit, what } => CheckpointError::Full { limit, what },
            Refusal::Counter => {
                CheckpointError::Unavailable("the counter of the file is not usable".into())
            }
        }
    }
}
