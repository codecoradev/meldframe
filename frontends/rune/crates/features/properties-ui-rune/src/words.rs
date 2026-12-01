//! The words of the panel: the choices of each segmented control as the web copy lists them, and what a note says. The rules
//! behind them (which settings have no effect, and when) are the app layer's: a note arrives as data and this words it.

use meldframe_app_model::{Axis, LayoutNote, Side, Sides};
use meldframe_protocol::{Align, Justify, LayoutMode, SizeMode};

pub(crate) const LAYOUT_MODES: [(LayoutMode, &str); 3] = [
    (LayoutMode::None, "Free"),
    (LayoutMode::Row, "Row"),
    (LayoutMode::Column, "Column"),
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
