//! How the field draws its text: the node's own size, weight and line height through the zoom, so that the text stays where the
//! canvas draws it. The numbers are the node's (file content, read from the document the app layer holds, so they do not depend on
//! what is selected); a node whose size is not a positive number gets the body size of the token table.

use meldframe_app::App;
use meldframe_ui_rune::bound::{font_size, font_weight};
use rune::TextStyle;

/// The text style of the field for the node `id`: its font size times the zoom, its weight, and the line height the layout core
/// pins (one measured `M` rounded up to a whole pixel, `meldframe-text-rune`), so a line of the field is as tall as a line the
/// canvas lays out at the same zoom.
pub fn text_style(app: &App, id: &str) -> TextStyle {
    let node = app.nodes().iter().find(|n| n.id == id);
    let (size, weight) = match node.map(|n| (n.font_size, n.font_weight)) {
        Some((size, weight)) if size.is_finite() && size > 0.0 => (size as f32, f32::from(weight)),
        _ => (font_size::BODY, font_weight::REGULAR),
    };
    let zoom = app.state().camera.zoom as f32;
    let base = TextStyle::new(size * zoom, weight);
    let line = rune::text::measure("M", &[], base, None).1.ceil().max(1.0);
    base.lh(line)
}
