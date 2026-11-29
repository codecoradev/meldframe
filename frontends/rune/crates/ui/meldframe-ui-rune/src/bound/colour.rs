//! The colour roles of the token table as Rune colours, for either theme.

use meldframe_ui::tokens::{Colour, Effect, Theme};
use rune::{Color, Shadow, color::hex};

/// The function of the table's translucent colours, as the table spells it.
const RGBA: &str = "rgba";

/// The colour of a plain `#rrggbb` role in `theme`.
pub fn colour(theme: Theme, role: Colour) -> Color {
    hex(role.value(theme)).unwrap_or(Color::TRANSPARENT)
}

/// The colour of a translucent role (`rgba(r,g,b,a)` or `#rrggbb`) in `theme`; a role that is a shadow has none and
/// answers transparent.
pub fn effect(theme: Theme, role: Effect) -> Color {
    parse_colour(role.value(theme)).unwrap_or(Color::TRANSPARENT)
}

/// The shadow of a role written `<x> <y> <blur> rgba(...)` (the three `shadow-*` roles) in `theme`, with no spread, drawn
/// outside the box; `None` for a role that is not a shadow.
pub fn shadow(theme: Theme, role: Effect) -> Option<Shadow> {
    let value = role.value(theme);
    let (lengths, colour) = value.split_at(value.find('(')?.checked_sub(RGBA.len())?);
    let mut parts = lengths
        .split_whitespace()
        .map(|p| p.trim_end_matches("px").parse::<f32>());
    let (x, y, blur) = (
        parts.next()?.ok()?,
        parts.next()?.ok()?,
        parts.next()?.ok()?,
    );
    Some(Shadow {
        x,
        y,
        blur,
        color: parse_colour(colour)?,
        ..Shadow::default()
    })
}

/// `#rrggbb` or `rgba(r,g,b,a)`; nothing else.
fn parse_colour(text: &str) -> Option<Color> {
    let text = text.trim();
    if text.starts_with('#') {
        return hex(text);
    }
    let inner = text
        .strip_prefix(RGBA)?
        .strip_prefix('(')?
        .strip_suffix(')')?;
    let mut n = inner.split(',').map(str::trim);
    let channel = |s: Option<&str>| s?.parse::<u8>().ok();
    let (r, g, b) = (channel(n.next())?, channel(n.next())?, channel(n.next())?);
    let alpha = n.next()?.parse::<f32>().ok()?;
    Some(hex(&format!("#{r:02x}{g:02x}{b:02x}"))?.alpha(alpha))
}
