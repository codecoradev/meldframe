//! The banners over the top of the canvas. Both live regions are always on the page and the banners are put into them, because a region
//! that appears together with its text is not announced: the alert is for what must interrupt (a danger), the status for the rest. The
//! stack takes no pointer, so the canvas under it still works; only a banner's button does.

use crate::banner::{Banner, BannerAction, Tone};
use crate::keys;
use crate::look::{floating, small, tone};
use crate::out::Send;
use meldframe_ui_rune::bound::{self, Theme, radius, space};
use meldframe_ui_rune::controls::{Button, Size};
use rune::{El, col, row, text};

/// The widest a banner gets: 18 steps of the largest space token, the `max-w-xl` of the web copy.
const MAX_WIDTH: f32 = 18.0 * space::S6;

fn item<S: 'static>(theme: Theme, b: &Banner, send: &Send<S>) -> El {
    let (fill, ink) = tone(theme, b.tone);
    let mut line = row()
        .key(keys::banner(b.id))
        .items_center()
        .gap(space::S3)
        .w_full()
        .max_w(MAX_WIDTH)
        .mb(space::S2)
        .py(space::S2)
        .pl(space::S4)
        .pr(space::S2)
        .radius(radius::MD)
        .fill(fill)
        .child(
            text(b.text.clone())
                .key("text")
                .font(small())
                .color(ink)
                .wrap_anywhere()
                .grow(1.0)
                .shrink()
                .min_w(0.0),
        );
    if let Some(a) = b.action {
        let send = send.clone();
        let key = match a {
            BannerAction::Retry => keys::RETRY,
            BannerAction::Reload => keys::RELOAD,
        };
        let press = Button::new(key, a.label())
            .size(Size::Small)
            .on_press(move |s: &mut S| send(s, a.out()))
            .build(&bound::shared_kit(theme));
        line = line.child(press);
    }
    floating(theme, line)
}

/// The stack at the top of the window: the alert region with the dangers, then the status region with the warnings.
pub(crate) fn stack<S: 'static>(theme: Theme, banners: &[Banner], send: &Send<S>) -> El {
    let region = |key, role, danger: bool| {
        banners
            .iter()
            .filter(|b| (b.tone == Tone::Danger) == danger)
            .fold(col().key(key).role(role).w_full().items_center(), |r, b| {
                r.child(item(theme, b, send))
            })
    };
    col()
        .key("banners")
        .items_center()
        .px(space::S4)
        .pin(Some(0.0), Some(space::S4), Some(0.0), None)
        .child(region(keys::ALERTS, "alert", true))
        .child(region(keys::STATUSES, "status", false))
}
