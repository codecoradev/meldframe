//! The words and the number formats of the panel: the choices of each control, what a note says, and the numbers a field shows.
//!
//! The rules behind the words (which settings have no effect, and when) are the app layer's: a note arrives as data and this words it.

use meldframe_app_model::{Axis, LayoutNote, Side, Sides};
use meldframe_protocol::{Align, Justify, LayoutMode, SizeMode, TrackKind};
use meldframe_protocol::{BorderPosition, TextAlign};

pub(crate) const LAYOUT_MODES: [(LayoutMode, &str); 4] = [
    (LayoutMode::None, "Free"),
    (LayoutMode::Row, "Row"),
    (LayoutMode::Column, "Column"),
    (LayoutMode::Grid, "Grid"),
];
/// The kinds of a track of a grid.
pub(crate) const TRACK_KINDS: [(TrackKind, &str); 3] = [
    (TrackKind::Fixed, "Fixed"),
    (TrackKind::Fill, "Fill"),
    (TrackKind::Hug, "Hug"),
];
pub(crate) const ALIGNS: [(Align, &str); 3] = [
    (Align::Start, "Start"),
    (Align::Center, "Center"),
    (Align::End, "End"),
];
pub(crate) const JUSTIFIES: [(Justify, &str); 4] = [
    (Justify::Start, "Start"),
    (Justify::Center, "Center"),
    (Justify::End, "End"),
    (Justify::Between, "Between"),
];
/// The places along a grid cell, for a grid frame: `between` has no meaning there (the app layer's note says it counts as start), so
/// the control does not offer it.
pub(crate) const GRID_JUSTIFIES: [(Justify, &str); 3] = [
    (Justify::Start, "Start"),
    (Justify::Center, "Center"),
    (Justify::End, "End"),
];
pub(crate) const SIZE_MODES: [(SizeMode, &str); 3] = [
    (SizeMode::Fixed, "Fixed"),
    (SizeMode::Hug, "Hug"),
    (SizeMode::Fill, "Fill"),
];
/// The sides in the order of the boards, with the part of a key and of a label that names them.
pub(crate) const SIDES: [(Side, &str); 4] = [
    (Side::Top, "top"),
    (Side::Right, "right"),
    (Side::Bottom, "bottom"),
    (Side::Left, "left"),
];

/// The value of one side.
pub(crate) fn side_of(s: &Sides, side: Side) -> f64 {
    match side {
        Side::Top => s.top,
        Side::Right => s.right,
        Side::Bottom => s.bottom,
        Side::Left => s.left,
    }
}

/// The nine weights the model takes: the weight, the part of the key of its menu row, and its name.
pub(crate) const WEIGHTS: [(u16, &str, &str); 9] = [
    (100, "weight-100", "Thin"),
    (200, "weight-200", "Extra Light"),
    (300, "weight-300", "Light"),
    (400, "weight-400", "Regular"),
    (500, "weight-500", "Medium"),
    (600, "weight-600", "Semi Bold"),
    (700, "weight-700", "Bold"),
    (800, "weight-800", "Extra Bold"),
    (900, "weight-900", "Black"),
];
/// The alignments of a text in its box: the value, the word on a segment (the web's has an icon) and the accessible name.
pub(crate) const TEXT_ALIGNS: [(TextAlign, &str, &str); 3] = [
    (TextAlign::Left, "Left", "Align left"),
    (TextAlign::Center, "Center", "Align center"),
    (TextAlign::Right, "Right", "Align right"),
];
pub(crate) const BORDER_POSITIONS: [(BorderPosition, &str); 3] = [
    (BorderPosition::Inside, "Inside"),
    (BorderPosition::Center, "Center"),
    (BorderPosition::Outside, "Outside"),
];

/// The note the position fields carry while the layout decides the position.
pub(crate) const POSITION_NOTE: &str = "Set by the auto layout of the parent.";

fn axis(a: Axis) -> &'static str {
    match a {
        Axis::Width => "width",
        Axis::Height => "height",
    }
}

/// What a note says to the person.
pub(crate) fn note(n: &LayoutNote) -> String {
    match *n {
        LayoutNote::FillUnderHug { axis: a } => format!(
            "Fill {0} needs a parent with auto layout that does not hug: the export keeps this {0}.",
            axis(a)
        ),
        LayoutNote::AbsoluteFillIgnored { axis: a } => format!(
            "Fill {0} has no effect on an absolute node: it keeps its own {0}.",
            axis(a)
        ),
        LayoutNote::HugIgnored { axis: a } => format!(
            "Hug {0} only applies to text and to a frame with auto layout: this {0} stays fixed.",
            axis(a)
        ),
        LayoutNote::MarginIgnored {} => "The margin takes no room here: this node is not in the flow of an auto layout parent (there is none, or the node is absolute), so it sits where its position says.".to_owned(),
        LayoutNote::AbsoluteIgnored {} => "Absolute has no effect here: the parent has no auto layout, so every child sits at its own position.".to_owned(),
        LayoutNote::CellOnFlowParent {} => {
            "A cell names a place in a grid frame: this parent has no grid, so the cell is not read.".to_owned()
        }
        LayoutNote::BetweenIgnoredInGrid {} => {
            "Between has no meaning in a grid: it counts as start.".to_owned()
        }
        LayoutNote::FillChildFixedInHugTrack { axis: a } => format!(
            "Fill {0} spans a hug track: the grid and the export keep this {0} at its own size.",
            axis(a)
        ),
    }
}

/// A number as a field shows it: two decimals at most and no trailing zero, and never `-0`.
pub(crate) fn round2(v: f64) -> String {
    format!("{}", (v * 100.0).round() / 100.0 + 0.0)
}

/// An opacity of 0 to 1 as the percentage its field shows, whole.
pub(crate) fn percent(opacity: f64) -> String {
    format!("{}", (opacity * 100.0).round() + 0.0)
}

/// The position of a gradient stop as a percentage of one decimal: the file holds 0 to 1.
pub(crate) fn stop_percent(pos: f64) -> String {
    format!("{}", (pos * 1000.0).round() / 10.0 + 0.0)
}
