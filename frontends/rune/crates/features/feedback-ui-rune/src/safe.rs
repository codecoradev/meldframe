//! The one place this crate makes a text from outside safe to show: the two screens that have no app layer behind them (the error page,
//! and the reason a canvas could not start) get their text from the platform or the server directly, so rule U9 is kept here, once.

/// `text` as the helper of rule U9 makes it (`meldframe_text::label`: no control, direction or invisible character, one line), cut to
/// `max` characters.
pub(crate) fn safe(text: &str, max: usize) -> String {
    meldframe_text::label(text, max)
}
