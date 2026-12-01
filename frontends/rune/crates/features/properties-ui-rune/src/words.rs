//! The words and the number format of the panel. The rules behind the words (which settings have no effect, and when) are the app
//! layer's: a note arrives as data and this words it.

/// The note the position fields carry while the layout decides the position.
pub(crate) const POSITION_NOTE: &str = "Set by the auto layout of the parent.";

/// A number as a field shows it: two decimals at most and no trailing zero, and never `-0`.
pub(crate) fn round2(v: f64) -> String {
    format!("{}", (v * 100.0).round() / 100.0 + 0.0)
}
