//! Every variable of a file as CSS custom properties, for the Export variables dialog.

use crate::error::ExportError;
use crate::options::MAX_OUTPUT_BYTES;
use crate::report::Finding;
use crate::vars;
use meldframe_protocol::Variables;

/// Every variable of a file as CSS custom properties, for the Export variables dialog (D8).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct VariablesExport {
    /// One declaration per line, in the blocks of [`export_frame`]: `:root` for the default mode of each collection
    /// and `:root[data-mode-<collection>="<mode>"]` for each other mode. Empty when the file has no variable.
    pub css: String,
    /// Collections that hold a variable, variables, and rules written (`:root` and one per other mode).
    pub collections: usize,
    pub variables: usize,
    pub blocks: usize,
    /// What could not be written as it is stored: `missing_value`, `invalid_colour`, `unresolved_alias`.
    pub warnings: Vec<Finding>,
}

/// Every variable of the file, not only the ones a frame uses, as CSS custom properties (ADR-0019 names: `--<collection>-<name>`),
/// one declaration per line. A colour is written as its stored hex, lowercased, alpha included; an alias is `var(--other)`. Pure
/// and deterministic. More than [`MAX_OUTPUT_BYTES`] is [`ExportError::TooLarge`].
pub fn export_variables(vars: &Variables) -> Result<VariablesExport, ExportError> {
    let (css, collections, blocks, report) = vars::file(vars);
    if css.len() > MAX_OUTPUT_BYTES {
        return Err(ExportError::TooLarge {
            bytes: css.len(),
            max: MAX_OUTPUT_BYTES,
        });
    }
    Ok(VariablesExport {
        css,
        collections,
        variables: vars.variables.len(),
        blocks,
        warnings: report.warnings,
    })
}
