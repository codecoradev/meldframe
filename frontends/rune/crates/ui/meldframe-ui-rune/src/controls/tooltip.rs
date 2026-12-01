//! The tooltip: a label, and a shortcut when there is one, on a control that is never a standing element. The look is the web
//! tooltip's from the tokens (`surface-raised`, a hairline `menu-border` edge, radius `md`, the popover shadow); the behaviour is
//! Rune's own (`El::help`), which has the web machine's two timings: it opens when the pointer has rested on the trigger for 400 ms
//! (`TOOLTIP_DELAY`), a neighbour opens at once within 300 ms of the last one hiding (`TOOLTIP_SKIP`), the keyboard focusing the
//! trigger shows it at once, and a press, a key (Escape) or the pointer leaving hides it.
//!
//! A shell gives Rune the look once, with `controls::mount`; a control then gets its tooltip from `with`, or from the `shortcut` of
//! an icon button (whose label is its tooltip). A gallery draws one open with `Tooltip::open`, which is a kit tooltip element in the
//! layer and not Rune's, built with the same look.

use super::{Kit, theme_of};
use crate::bound::{Colour as C, HAIRLINE, colour, radius, space};
use rune::{El, HelpLook, Shortcut};
use rune_kit::{TooltipAppearance, TooltipStyle};

/// The wait before the first tooltip of a group opens, in seconds (`TOOLTIP_DELAY_MS` of `packages/web-chrome/src/react/Tooltip.tsx`).
pub const TOOLTIP_DELAY: f64 = 0.4;

/// How long after one hid its neighbour still opens at once, in seconds (`TOOLTIP_SKIP_MS` of the same file).
pub const TOOLTIP_SKIP: f64 = 0.3;

/// The look of a tooltip in the theme of `k`.
pub fn style(k: &Kit) -> TooltipStyle {
    let theme = theme_of(k);
    TooltipStyle::from_kit(k, TooltipAppearance::Compact)
        .fill(colour(theme, C::SurfaceRaised))
        .border(HAIRLINE, colour(theme, C::MenuBorder))
        .radius(radius::MD)
        .padding(space::S2, space::S1)
        .font(crate::bound::text_style(
            crate::bound::font_size::SMALL,
            crate::bound::font_weight::REGULAR,
        ))
        .ink(colour(theme, C::Text))
        .shadows(k.elevation.md.clone())
}

/// The look and the two timings, as Rune's `Cx::help_look` takes them.
pub fn look(k: &Kit) -> HelpLook {
    style(k)
        .help_look()
        .delay(TOOLTIP_DELAY)
        .skip_delay(TOOLTIP_SKIP)
}

/// A shortcut as a menu shows it: `cmd+k` is the platform's Command key and K; text that is not a shortcut is shown as it is.
pub fn keys(shortcut: &str) -> String {
    let s = shortcut.trim();
    match s.parse::<Shortcut>() {
        Ok(sc) => sc
            .menu_keycaps()
            .join(if cfg!(target_os = "macos") { "" } else { "+" }),
        Err(_) => s.to_owned(),
    }
}

/// The words of a tooltip: the label, then the shortcut.
pub fn words(label: &str, shortcut: Option<&str>) -> String {
    match shortcut.map(keys).filter(|k| !k.is_empty()) {
        Some(keys) => format!("{label}  {keys}"),
        None => label.to_owned(),
    }
}

/// `e` with a tooltip of `label` and `shortcut`.
pub fn with(e: El, label: &str, shortcut: Option<&str>) -> El {
    e.help(words(label, shortcut))
}

/// A tooltip drawn open: the kit's tooltip element in `layer`, anchored to `trigger`, in the look of `style`.
pub fn open(
    k: &Kit,
    key: &str,
    trigger: El,
    label: &str,
    shortcut: Option<&str>,
    layer: &mut Vec<El>,
) -> El {
    rune_kit::Tooltip::new(key)
        .trigger(trigger)
        .label(words(label, shortcut))
        .open(true)
        .render(&style(k), layer)
}
