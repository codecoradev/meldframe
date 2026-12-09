//! Export feature module (E4.1): a frame of a file as HTML with plain CSS or Tailwind v4 utilities.
//!
//! [`export_frame`] is a pure function. It reads the same render step as the canvas (`meldframe_render::resolve_with`:
//! nodes, variables and the modes picked, to painted boxes) for everything the canvas paints, the node for the fields
//! that layout reads, and the layout core for the size of text and of a fill that its siblings squeeze. A bound
//! field is `var(--...)` (ADR-0019), the document is the contract of `docs/fidelity-contract.md`, and whatever the
//! export cannot carry is in the [`Report`]. The table of `meldframe_render::coverage` says which node fields it
//! renders, and the tests of this crate check the table against the output.
//!
//! The HTML is a whole document. In [`Format::Css`] the stylesheet is inline and every rule selects
//! `[data-node="<id>"]`; in [`Format::Tailwind`] the elements carry utilities and the document links
//! [`ExportOptions::css_href`], which is [`Export::css`] after Tailwind has built it: that text is the input for the
//! Tailwind v4 compiler (the variables, the font and the reset) and needs the utilities of the HTML added.

mod decl;
mod emit;
mod error;
mod frame;
mod grid;
mod names;
mod options;
mod paint;
mod prop;
mod report;
mod result;
mod tool;
mod tw;
mod variables_export;
mod vars;

pub use error::ExportError;
pub use frame::export_frame;
pub use options::{ExportOptions, Format, MAX_OUTPUT_BYTES};
pub use report::{Finding, Report};
pub use result::Export;
pub use tool::{DESCRIPTION, ExportModule, TOOL};
pub use variables_export::{VariablesExport, export_variables};
