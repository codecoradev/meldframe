//! The result of an export: the document, the stylesheet and the report.

use crate::report::Report;

/// The result: the document, the stylesheet, and what could not be carried.
#[derive(Debug, Clone)]
pub struct Export {
    pub html: String,
    pub css: String,
    pub report: Report,
}
