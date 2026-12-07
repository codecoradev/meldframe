//! Layout: the box of every node, from hug, fill and auto layout rules.
//!
//! The layout result is the source of truth for geometry (ADR-0003); export translates it to CSS.
//! Text sizes come through the [`TextMeasurer`] seam so the crate stays free of I/O.

pub mod conformance;
mod contract;
mod fill;
mod findings;
mod grid;
mod grid_findings;
mod grid_hug;
mod grid_place;
mod grid_tracks;
mod measure;
mod pass;
mod place;
mod rect;
mod size;
mod tree;

pub use contract::{TEXT_OUTSIDE_CONTRACT_MESSAGE, text_outside_contract};
pub use findings::{LayoutFinding, layout_findings};
pub use measure::{MAX_MEASURE, StubMeasurer, TextMeasurer, is_size};
pub use pass::{compute_rects, compute_rects_indexed, grid_spots};
pub use rect::Rect;
pub use tree::{is_grid_frame, is_layout_frame};

use pass::Layout;
