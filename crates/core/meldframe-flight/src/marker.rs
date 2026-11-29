//! What a removed secret is replaced by.
//!
//! The marker has its own module so that the passes of the scrubber and the scrubber itself can all name it without
//! using each other in a circle.

/// What a removed secret is replaced by. It holds no character that a JSON string or a URL treats as a delimiter, so a
/// scrubbed line is still the line it was.
pub const REDACTED: &str = "[redacted]";
