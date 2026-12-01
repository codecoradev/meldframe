//! The colour roles of the token table as Rune colours, for either theme.
//!
//! A value of the table that does not parse is a defect of the table, and the test of `tests/bound.rs` resolves every role of
//! both themes. `colour` and `effect` therefore stop the view with a message that names the token, so that nothing is ever drawn
//! transparent by mistake; `try_colour`, `try_effect` and `parse` return the error for a caller (a test) that wants to see it.

use meldframe_ui::tokens::{Colour, Effect, Theme};
use rune::{Color, Shadow, color::hex};
use std::fmt;

/// The function of the table's translucent colours, as the table spells it.
const RGBA: &str = "rgba";

/// A value of the token table that is not a colour: the text, and what is wrong with it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TokenError {
    text: String,
    why: &'static str,
}

impl fmt::Display for TokenError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            f,
            "{:?} is not a colour of the table: {}",
            self.text, self.why
        )
    }
}

impl std::error::Error for TokenError {}

/// The colour of a plain `#rrggbb` role in `theme`.
///
/// # Panics
/// When the table's text for the role does not parse, naming the token.
pub fn colour(theme: Theme, role: Colour) -> Color {
    let key = format!("colour.{}.{}", theme.name(), role.name());
    resolve(&key, role.value(theme))
}

/// The colour of a translucent role (`rgba(r,g,b,a)` or `#rrggbb`) in `theme`.
///
/// # Panics
/// When the role is a shadow (use [`shadow`]) or its text does not parse, naming the token.
pub fn effect(theme: Theme, role: Effect) -> Color {
    let key = format!("colour.{}.{}", theme.name(), role.name());
    resolve(&key, role.value(theme))
}

/// [`colour`] with the error given back.
pub fn try_colour(theme: Theme, role: Colour) -> Result<Color, TokenError> {
    parse(role.value(theme))
}

/// [`effect`] with the error given back: a shadow role is an error here (it has no colour of its own).
pub fn try_effect(theme: Theme, role: Effect) -> Result<Color, TokenError> {
    parse(role.value(theme))
}

/// The colour of `value`, the table's text of the token `key`; stops with both when it does not parse.
pub fn resolve(key: &str, value: &str) -> Color {
    parse(value).unwrap_or_else(|e| panic!("token {key}: {e}"))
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
        color: parse(colour).ok()?,
        ..Shadow::default()
    })
}

/// `#rrggbb` or `rgba(r,g,b,a)` with the channels 0 to 255 and the alpha 0 to 1; nothing else.
pub fn parse(text: &str) -> Result<Color, TokenError> {
    let fail = |why| TokenError {
        text: text.to_owned(),
        why,
    };
    let trimmed = text.trim();
    if trimmed.starts_with('#') {
        return hex(trimmed).ok_or_else(|| fail("a hex colour is # and six hex digits"));
    }
    let inner = trimmed
        .strip_prefix(RGBA)
        .and_then(|t| t.strip_prefix('('))
        .and_then(|t| t.strip_suffix(')'))
        .ok_or_else(|| fail("it is neither a hex colour nor an rgba of four numbers"))?;
    let parts: Vec<&str> = inner.split(',').map(str::trim).collect();
    let [r, g, b, a] = parts[..] else {
        return Err(fail("rgba takes four numbers"));
    };
    let channel = |s: &str| {
        s.parse::<u8>()
            .map_err(|_| fail("a channel is a whole number from 0 to 255"))
    };
    let alpha = a
        .parse::<f32>()
        .ok()
        .filter(|a| (0.0..=1.0).contains(a))
        .ok_or_else(|| fail("an alpha is a number from 0 to 1"))?;
    let (r, g, b) = (channel(r)?, channel(g)?, channel(b)?);
    let base = hex(&format!("#{r:02x}{g:02x}{b:02x}"))
        .ok_or_else(|| fail("the channels do not make a colour"))?;
    Ok(base.alpha(alpha))
}
