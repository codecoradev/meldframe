//! Why an export is refused, and the stable code of each reason.

/// Why an export is refused. Each has a stable code (`docs/error-codes.md`, "Export codes").
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ExportError {
    /// The id is not a node of the file.
    NotFound,
    /// The node is not a frame.
    NotAFrame,
    /// The output is larger than the limit.
    TooLarge { bytes: usize, max: usize },
}

impl ExportError {
    pub fn code(&self) -> &'static str {
        match self {
            ExportError::NotFound => "E_NODE_NOT_FOUND",
            ExportError::NotAFrame => "E_NOT_A_FRAME",
            ExportError::TooLarge { .. } => "E_EXPORT_TOO_LARGE",
        }
    }
}

impl std::fmt::Display for ExportError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            ExportError::NotFound => f.write_str("no node has that id"),
            ExportError::NotAFrame => f.write_str("only a frame can be exported"),
            ExportError::TooLarge { bytes, max } => write!(
                f,
                "the export is {bytes} bytes and the limit is {max}: export a smaller frame"
            ),
        }
    }
}

impl std::error::Error for ExportError {}
