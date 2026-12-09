//! The export of one frame of a file, the entry point of the crate.

use crate::emit;
use crate::error::ExportError;
use crate::options::ExportOptions;
use crate::result::Export;
use meldframe_protocol::{Node, Variables};

/// Export frame `frame` and everything inside it. A top-level frame sits at its own x and y; a frame inside another
/// sits at the origin. Pure and deterministic: the same file gives the same bytes.
pub fn export_frame(
    nodes: &[Node],
    vars: &Variables,
    frame: &str,
    options: &ExportOptions<'_>,
) -> Result<Export, ExportError> {
    emit::export(nodes, vars, frame, options)
}
