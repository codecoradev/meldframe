//! A segmented control, a radio group built here from the tokens because the kit has none.
//!
//! The chosen option alone is in the Tab order, and the arrow keys, Home and End move the choice and the focus together, as in the web's.
//! It keeps no state: the chosen option is given, and a press asks for another.

use crate::ctx::Ctx;
use meldframe_ui_rune::bound::{
    Colour as C, HAIRLINE, font_size, font_weight, radius, size, space, stroke, text_style,
};
use rune::{Color, El, Orientation, Tx, row, text};
use std::rc::Rc;

/// The options as `(shown, name)` (the words on a segment and its accessible name, the same for most), the index of the chosen one (none
/// when the node holds a value the control does not list: no segment is shown chosen, and Rune makes the first the Tab stop, as the web's does), and what a press of option `i` does. `key` is the group's;
/// each option is `<key>-<shown in lower case>`.
pub(crate) fn segmented<S: 'static>(
    ctx: &Ctx<S>,
    key: &str,
    label: &str,
    options: &[(&str, &str)],
    chosen: Option<usize>,
    pick: impl Fn(&mut S, usize, &mut Tx) + 'static,
) -> El {
    let c = |role| ctx.c(role);
    let pick = Rc::new(pick);
    let n = options.len();
    let mut group = row()
        .key(format!("prop-{key}"))
        .role("radiogroup")
        .label(label)
        .orientation(Orientation::Horizontal)
        .focus_group()
        .w_full()
        .fill(c(C::Field))
        .radius(radius::MD)
        .padding(space::S1);
    for (i, (shown, name)) in options.iter().enumerate() {
        let on = chosen == Some(i);
        let (weight, ink) = if on {
            (font_weight::SEMIBOLD, c(C::TextStrong))
        } else {
            (font_weight::MEDIUM, c(C::TextMuted))
        };
        let mut caption = text(*shown)
            .key("label")
            .font(text_style(font_size::SMALL, weight))
            .color(ink)
            .a11y_hidden();
        if !on {
            caption = caption.group_color(c(C::Text));
        }
        let press = pick.clone();
        let mut option = row()
            .key(format!(
                "prop-{key}-{}",
                shown.to_lowercase().replace(' ', "-")
            ))
            .role("radio")
            .label(*name)
            .focusable(true)
            .focus_selected(on)
            .checked(on)
            .position_in_set(i + 1, n)
            .h(size::CONTROL_MD)
            .grow(1.0)
            .min_w(0.0)
            .center()
            .radius(radius::SM)
            .border(
                HAIRLINE,
                if on {
                    c(C::BorderStrong)
                } else {
                    Color::TRANSPARENT
                },
            )
            .focus_ring(stroke::FOCUS, stroke::FOCUS_OFFSET, c(C::Selection))
            .child(caption)
            .press_on_return()
            .on_press_tx(move |s: &mut S, tx: &mut Tx| press(s, i, tx));
        if on {
            option = option.fill(c(C::ControlSelected));
        }
        group = group.child(option);
    }
    group
}
