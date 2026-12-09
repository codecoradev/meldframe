//! The model of a grid frame: the tracks of its columns and rows, and the cell of a child (`docs/grid-layout.md`
//! section 4). Plain data; the limits and the structural rules are checked in `meldframe-core (check)`.

use serde::{Deserialize, Serialize};
use ts_rs::TS;

/// What decides the size of a [`Track`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize, Serialize, TS)]
#[serde(rename_all = "lowercase")]
#[ts(export)]
pub enum TrackKind {
    /// A size in px, given in `size`.
    Fixed,
    /// A share of the free space (`size` is the share, 1 when absent).
    Fill,
    /// As large as what is in it.
    Hug,
}

/// One column or one row of a grid frame.
#[derive(Debug, Clone, Copy, PartialEq, Deserialize, Serialize, TS)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
#[ts(export)]
pub struct Track {
    pub kind: TrackKind,
    /// `fixed`: the width or height in px (required). `fill`: the share of the free space, from 1 to 100 (optional,
    /// 1 when absent). `hug`: none, a size on a hug track is refused.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub size: Option<f64>,
}

fn one() -> u32 {
    1
}

fn is_one(n: &u32) -> bool {
    *n == 1
}

/// The place of a child in a grid frame. `col` and `row` are column and row numbers counted from 1 and come together or
/// not at all; with neither, the child takes the next free cell, row by row. The spans are how many columns and rows it
/// covers, 1 when absent. Every number is from 1 to 256.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize, Serialize, TS)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
#[ts(export)]
pub struct Cell {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub col: Option<u32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub row: Option<u32>,
    #[serde(default = "one", skip_serializing_if = "is_one")]
    #[ts(as = "Option<u32>", optional)]
    pub col_span: u32,
    #[serde(default = "one", skip_serializing_if = "is_one")]
    #[ts(as = "Option<u32>", optional)]
    pub row_span: u32,
}
