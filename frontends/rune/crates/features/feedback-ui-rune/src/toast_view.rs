//! The toast: a short message over the bottom of the canvas (a refusal, a problem with an image). The live region is always on the page
//! and the message is put into it, and each message is an element of its own (a key on its number), so the same words said twice are
//! read again. The region takes no pointer, so the canvas under it still works; only the message does.

use crate::keys;
use crate::look::{floating, small, tone};
use crate::out::{Out, Send};
use crate::toast::Toast;
use meldframe_ui_rune::bound::{self, Theme, radius, space};
use meldframe_ui_rune::controls::IconButton;
use rune::{El, row, text};
use rune_kit::ControlSize;

/// The widest a message gets: 12 steps of the largest space token, the `max-w-96` of the web copy.
const MAX_WIDTH: f32 = 12.0 * space::S6;

/// Where the region stands over the bottom edge: 4 steps of the fifth space token, the `bottom-24` of the web copy, above the tool bar.
const BOTTOM: f32 = 4.0 * space::S5;

fn message<S: 'static>(theme: Theme, t: &Toast, send: &Send<S>) -> El {
    let (fill, ink) = tone(theme, t.tone);
    let k = bound::shared_kit(theme);
    let send = send.clone();
    let close = IconButton::new(keys::TOAST_CLOSE, "Dismiss", k.glyph.close)
        .size(ControlSize::Mini)
        .on_press(move |s: &mut S| send(s, Out::DismissToast))
        .build(&k);
    floating(
        theme,
        row()
            .key(keys::toast(t.id))
            .items_center()
            .gap(space::S2)
            .max_w(MAX_WIDTH)
            .py(space::S1)
            .pl(space::S4)
            .pr(space::S1)
            .radius(radius::MD)
            .fill(fill)
            .child(
                text(t.text.clone())
                    .key("text")
                    .font(small())
                    .color(ink)
                    .wrap_anywhere()
                    .grow(1.0)
                    .shrink()
                    .min_w(0.0)
                    .py(space::S1),
            )
            .child(close),
    )
}

/// The region at the bottom centre, with the message in it when there is one.
pub(crate) fn region<S: 'static>(theme: Theme, toast: Option<&Toast>, send: &Send<S>) -> El {
    let region = row()
        .key(keys::TOAST_REGION)
        .role("status")
        .justify_center()
        .px(space::S4)
        .pin(Some(0.0), None, Some(0.0), Some(BOTTOM));
    match toast {
        Some(t) => region.child(message(theme, t, send)),
        None => region,
    }
}
