//! The tokens of `meldframe-ui` bound to Rune values (U4): the one place that turns a colour, a size, a type style or a
//! duration of the token table into something a Rune element takes. A control reads from here and writes no value of its
//! own; `tests/bound.rs` compares what is bound with the table.

mod colour;
mod kit;
mod scale;

pub use colour::{TokenError, colour, effect, parse, resolve, shadow, try_colour, try_effect};
pub use kit::{HAIRLINE, kit, shared_kit};
pub use meldframe_ui::tokens::{
    Colour, Effect, Theme, duration, font_size, font_weight, opacity, radius, size, space, stroke,
};
pub use scale::{caption, duration_of, font_family, label, label_strong, mono, text_style};
