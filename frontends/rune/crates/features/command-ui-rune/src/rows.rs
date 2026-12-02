//! The list of the palette: one row for each entry, the highlighted one filled, one that cannot run dimmed.

use crate::chip::chip;
use crate::palette::Handlers;
use meldframe_app::palette::Entry;
use meldframe_ui_rune::bound::{self, Colour as C, opacity, radius, size, space};
use rune::{El, ScrollSpec, col, row, text};

/// The key of the element of an entry's row, which is also what the field names as its active descendant.
pub(crate) fn row_key(id: &str) -> String {
    format!("option-{id}")
}

/// How many rows the list shows before it scrolls.
const VISIBLE: f32 = 10.0;

/// The rows of `entries`, `at` being the highlighted one.
pub(crate) fn list<S: 'static>(
    entries: &[Entry],
    at: Option<usize>,
    c: &impl Fn(C) -> rune::Color,
    h: Handlers<S>,
) -> El {
    col()
        .key("palette-list")
        .role("listbox")
        .label("Commands")
        .padding(space::S1)
        .max_h(VISIBLE * size::CONTROL_LG + 2.0 * space::S1)
        .shrink()
        .min_h(0.0)
        .scroll(ScrollSpec {
            stick_bottom: false,
        })
        .children(
            entries
                .iter()
                .enumerate()
                .map(|(i, e)| entry(e, at == Some(i), c, h)),
        )
}

/// The row of one entry: its label cut at the card's edge, then its group, its detail and its shortcut.
fn entry<S: 'static>(
    e: &Entry,
    current: bool,
    c: &impl Fn(C) -> rune::Color,
    h: Handlers<S>,
) -> El {
    let small = |s: &str, ink: C| {
        text(s.to_owned())
            .font(bound::text_style(
                bound::font_size::CAPTION,
                bound::font_weight::REGULAR,
            ))
            .color(c(ink))
            .a11y_hidden()
    };
    let mut aside = row()
        .gap(space::S2)
        .center_y()
        .child(small(e.group, C::TextMuted));
    let mut said = vec![e.group.to_owned()];
    if let Some(detail) = &e.detail {
        aside = aside.child(
            small(detail, C::TextMuted)
                .font(
                    bound::text_style(bound::font_size::CAPTION, bound::font_weight::REGULAR)
                        .family(bound::font_family(true)),
                )
                .max_w(size::INSPECTOR / 2.0)
                .truncate(),
        );
        said.push(detail.clone());
    }
    if let Some(shortcut) = &e.shortcut {
        aside = aside.child(chip(c, shortcut));
        said.push(shortcut.clone());
    }
    let (id, enabled) = (e.id.clone(), e.enabled);
    let mut r = row()
        .key(row_key(&e.id))
        .role("option")
        .label(e.label.clone())
        .description(said.join(", "))
        .h(size::CONTROL_LG)
        .px(space::S3)
        .gap(space::S4)
        .center_y()
        .justify_between()
        .radius(radius::SM)
        .focusable(false)
        .focus_selected(current)
        .child(
            text(e.label.clone())
                .font(bound::text_style(
                    bound::font_size::SMALL,
                    bound::font_weight::REGULAR,
                ))
                .color(c(C::Text))
                .grow(1.0)
                .shrink()
                .min_w(0.0)
                .truncate()
                .a11y_hidden(),
        )
        .child(aside);
    if current {
        r = r.fill(c(C::Control));
    }
    if enabled {
        let pick = id.clone();
        r = r
            .on_pointer_move(move |s: &mut S, _| (h.pick)(s, &pick))
            .on_press(move |s: &mut S| (h.run)(s, &id));
    } else {
        r = r.aria_disabled(true).layer_opacity(opacity::DISABLED);
    }
    r
}
