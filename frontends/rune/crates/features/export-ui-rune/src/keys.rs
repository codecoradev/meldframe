//! The keys of the elements of the section, which the tests ask the tree for: fixed names, each made from what the part is.

pub const SECTION: &str = "export-section";
pub const HEADING: &str = "export-heading";
/// The group of the scale; a segment is `export-scale-<id>` (the scale as a number: `0.5`, `1`, `2`).
pub const SCALE: &str = "export-scale";
pub const PNG: &str = "export-png";
pub const PLAN: &str = "export-plan";
pub const HTML: &str = "export-html";
pub const HELP: &str = "export-help";

// The dialog.
pub const DIALOG: &str = "export";
pub const BODY: &str = "export-body";
pub const FOOTER: &str = "export-footer";
pub const TABS: &str = "export-tabs";
pub const HTML_TAB: &str = "export-html-tab";
pub const PNG_TAB: &str = "export-png-tab";
pub const STYLE: &str = "export-style";
pub const FILE: &str = "export-file";
pub const SIZE: &str = "export-size";
pub const ERROR: &str = "export-error";
pub const CODE: &str = "export-code";
pub const CUT: &str = "export-cut";
pub const NOTE: &str = "export-note";
pub const UNSUPPORTED: &str = "export-unsupported";
pub const WARNINGS: &str = "export-warnings";
pub const REVIEW: &str = "export-review";
pub const REVIEW_OPEN: &str = "export-review-open";
pub const SAID: &str = "export-said";
pub const CLOSE: &str = "export-close";
pub const COPY: &str = "export-copy";
pub const SAVE: &str = "export-save";
/// The scale, the plan and the button of the PNG tab, which the section's own (`SCALE`, `PLAN`, `PNG`) must not share a key with.
pub const DIALOG_SCALE: &str = "export-dialog-scale";
pub const DIALOG_PLAN: &str = "export-dialog-plan";
pub const DIALOG_PNG: &str = "export-dialog-png";
