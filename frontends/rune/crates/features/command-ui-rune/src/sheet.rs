//! The shortcut sheet: a card with every key and gesture the editor answers to, in groups, opened by `?` and closed by Escape.
//!
//! The groups are the app layer's (`meldframe_app::keys::sheet::sheet`, written for the platform, with Command in place of Control
//! on a Mac), and the card draws them: the name of a row on the left, its keys as chips on the right. A name is
//! never cut: when it does not fit beside its keys the row wraps, so the keys drop under the name, and a name wider than the card goes
//! onto more lines (the web copy wraps its names too, and keeps its keys beside them), so that every name is read whole and every key
//! is in view. It takes the focus when it opens (the close button) and gives it back when it closes. The web
//! copy is not modal and leaves the page alive; this one is a card of Rune's modal stack (so that the focus goes in and back by the
//! rules of `tests/focus.rs` of `meldframe-ui-rune`), which makes the page under it inert while it is open, and `?` closes it as
//! Escape does.
//!
//! The `?` literal in the card's `on_key` is a deliberate exception to the crate's "no key table" rule (U2), not a key table: the
//! card is the one place that can answer `?` while the sheet is open. The app layer's rule opens the sheet from the page and cannot
//! close it from inside: while the card has the focus its focus is `KeyFocus::Region`, which owns the plain keys, so the app layer
//! ignores `?`. The window never sends it either, because the card's `on_key` consumes the key first (Rune offers a key to the
//! focused element before the window's `on_key`).

use crate::chip::chip;
use meldframe_app::keys::sheet::SheetGroup;
use meldframe_ui_rune::bound::{self, Colour as C, HAIRLINE, colour, radius, size, space};
use meldframe_ui_rune::controls::{IconButton, Kit};
use rune::{El, Key, KeyEvent, ScrollSpec, Tx, col, row, text};
use rune_kit::ControlSize;

/// The sheet of `groups`.
#[derive(Debug)]
pub struct Sheet<'a> {
    groups: &'a [SheetGroup],
}

impl<'a> Sheet<'a> {
    pub fn new(groups: &'a [SheetGroup]) -> Sheet<'a> {
        Sheet { groups }
    }

    /// The card goes in `layer`, at the bottom right of the window; `close` is called by the close button, Escape and `?`.
    pub fn build<S: 'static>(self, k: &Kit, layer: &mut Vec<El>, close: fn(&mut S)) {
        let theme = if k.dark {
            bound::Theme::Dark
        } else {
            bound::Theme::Light
        };
        let c = |role| colour(theme, role);
        let button = IconButton::new("sheet-close", "Close shortcuts", k.glyph.close)
            .size(ControlSize::Mini)
            .on_press(close)
            .build(k);
        let header = row()
            .justify_between()
            .center_y()
            .child(
                text("Shortcuts")
                    .font(bound::label_strong())
                    .color(c(C::TextStrong)),
            )
            .child(button);
        let mut body = col().key("sheet-body").gap(space::S1);
        for group in self.groups {
            let mut section = col()
                .key(format!("group-{}", group.id))
                .role("group")
                .label(group.title)
                .gap(space::S1)
                .pt(space::S2)
                .child(
                    text(group.title)
                        .font(bound::text_style(
                            bound::font_size::CAPTION,
                            bound::font_weight::SEMIBOLD,
                        ))
                        .color(c(C::TextMuted))
                        .a11y_hidden()
                        .truncate(),
                );
            for r in &group.rows {
                let keys = row()
                    .gap(space::S1)
                    .children(r.keys.iter().map(|key| chip(&c, key)));
                section = section.child(
                    row()
                        .key(format!("row-{}", r.id))
                        .flex_wrap()
                        .gaps(space::S1, space::S3)
                        .center_y()
                        .justify_between()
                        .child(
                            text(r.name)
                                .font(bound::text_style(
                                    bound::font_size::SMALL,
                                    bound::font_weight::REGULAR,
                                ))
                                .color(c(C::Text))
                                .shrink()
                                .min_w(0.0)
                                .wrap_anywhere(),
                        )
                        .child(keys),
                );
            }
            body = body.child(section);
        }
        let panel = col()
            .key("sheet")
            .role("dialog")
            .label("Keyboard shortcuts")
            .w(size::INSPECTOR)
            .shrink()
            .min_h(0.0)
            .padding(space::S3)
            .gap(space::S1)
            .radius(radius::LG)
            .fill(c(C::SurfaceRaised))
            .border(HAIRLINE, c(C::MenuBorder))
            .child(header)
            .child(
                col()
                    .key("sheet-scroll")
                    .shrink()
                    .min_h(0.0)
                    .scroll(ScrollSpec {
                        stick_bottom: false,
                    })
                    .child(body),
            )
            .on_key(move |s: &mut S, ev: &KeyEvent, _: &mut Tx| {
                let question = matches!(&ev.key, Key::Text(t) if t == "?");
                if question {
                    close(s);
                }
                question
            })
            .modal(false, close);
        let panel = k.elevate(panel, &k.elevation.md);
        layer.push(
            col()
                .key("sheet-layer")
                .absolute(0.0, 0.0)
                .w_full()
                .h_full()
                .padding(space::S4)
                .items_end()
                .justify_end()
                .child(panel),
        );
    }
}
