//! What a request is, whatever carries it: the verbs of the routes a shell calls and what comes back, written once for the native
//! and the browser client. The app layer reads a refusal, so a status is an answer and not an error.

/// The verbs of the routes the shell calls.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Method {
    Get,
    Put,
    Post,
    /// The revoke of a grant and the delete of a file.
    Delete,
    /// Only the title of a file.
    Patch,
}

/// A request that got no answer: the network failed, or the answer was not text within the bound.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct NoAnswer;

/// The status and the text of an answer, not read.
pub type Answer = (u16, String);
