//! Why a call of the batch store failed, and the stable codes of the failures.

/// Every stable code a store call can fail with. `invalid` and `unavailable` are shared with the other tools.
pub const CODES: [&str; 4] = ["invalid", "activity_full", "not_found", "unavailable"];

/// Why a call failed. [`ActivityError::code`] is the stable code.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ActivityError {
    /// The input is wrong: a name, a count or a page size that does not fit its rule.
    Invalid(String),
    /// A cap is reached; `what` names it.
    Full { limit: usize, what: &'static str },
    /// The file has no batch with that number (or it is in another workspace).
    NotFound(u32),
    /// The store failed.
    Unavailable(String),
}

impl ActivityError {
    pub fn code(&self) -> &'static str {
        match self {
            ActivityError::Invalid(_) => "invalid",
            ActivityError::Full { .. } => "activity_full",
            ActivityError::NotFound(_) => "not_found",
            ActivityError::Unavailable(_) => "unavailable",
        }
    }

    /// Whether the same call can succeed later unchanged: only when the store failed.
    pub fn retryable(&self) -> bool {
        matches!(self, ActivityError::Unavailable(_))
    }
}

impl std::fmt::Display for ActivityError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            ActivityError::Invalid(why) => write!(f, "{why}"),
            ActivityError::Full { limit, what } => {
                write!(f, "at most {limit} {what}: the limit is reached")
            }
            ActivityError::NotFound(n) => write!(f, "this file has no batch {n}"),
            ActivityError::Unavailable(_) => write!(f, "the activity store is unavailable"),
        }
    }
}

impl std::error::Error for ActivityError {}
