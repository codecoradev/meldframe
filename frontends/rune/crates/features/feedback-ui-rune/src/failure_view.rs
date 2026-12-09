//! The page for a file that did not open, or an editor that could not start: what happened, whether the file changed and what to do. It
//! stands in the place of the editor, over the whole window. The title and the words are an alert; the detail, which is what the server
//! or the platform said (made safe by [`crate::failure`]), is plain text.

use crate::failure::ErrorPage;
use crate::keys;
use crate::look::{card, regular, semibold, small};
use crate::out::{Out, Send};
use meldframe_ui_rune::bound::{self, Colour, Theme, colour, font_size, radius, space};
use meldframe_ui_rune::controls::{Button, Variant};
use rune::{El, col, row, text};

/// The widest the card gets: 14 steps of the largest space token, the `max-w-md` of the web copy.
const MAX_WIDTH: f32 = 14.0 * space::S6;

/// The tallest the detail gets before it scrolls: 5 steps of the largest space token, the `max-h-40` of the web copy.
const DETAIL_MAX_HEIGHT: f32 = 5.0 * space::S6;

pub(crate) fn page<S: 'static>(theme: Theme, view: &ErrorPage, send: &Send<S>) -> El {
    let c = |role| colour(theme, role);
    let alert = col()
        .key("error-alert")
        .role("alert")
        .gap(space::S3)
        .child(
            text(view.title)
                .key(keys::ERROR_TITLE)
                .role("heading")
                .level(1)
                // The page takes the focus here when it shows (a heading with tabindex -1 in the web copy): focusable by a request and
                // not a Tab stop, so a Tab from it reaches Try again, and no ring is drawn around a heading.
                .focusable(true)
                .tab_index(-1)
                .no_focus_ring()
                .font(semibold(font_size::HEADING))
                .color(c(Colour::TextStrong)),
        )
        .child(
            text(view.text)
                .key("error-text")
                .font(regular(font_size::BODY))
                .color(c(Colour::TextSecondary))
                .wrap_anywhere()
                .min_w(0.0),
        );
    let mut card = card(theme, "error-card")
        .w_full()
        .max_w(MAX_WIDTH)
        .child(alert);
    if let Some(detail) = &view.detail {
        card = card.child(
            col()
                .key(keys::ERROR_DETAIL)
                .w_full()
                .max_h(DETAIL_MAX_HEIGHT)
                .scroll(Default::default())
                .padding(space::S3)
                .radius(radius::MD)
                .fill(c(Colour::Field))
                .child(
                    text(detail.clone())
                        .key("detail-text")
                        .font(small().family(bound::font_family(true)))
                        .color(c(Colour::TextMuted))
                        .wrap_anywhere()
                        .min_w(0.0),
                ),
        );
    }
    let send = send.clone();
    let again = Button::new(keys::ERROR_AGAIN, view.action)
        .variant(Variant::Primary)
        .on_press(move |s: &mut S| send(s, Out::TryAgain))
        .build(&bound::shared_kit(theme));
    col()
        .key(keys::ERROR_PAGE)
        .role("main")
        .w_full()
        .h_full()
        .items_center()
        .justify_center()
        .padding(space::S6)
        .fill(c(Colour::Canvas))
        .child(card.child(row().justify_end().child(again)))
}
