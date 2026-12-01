//! What the controls share: the variant kit, the theme of a kit, the name fallback and the mount of a page.

use super::{Kit, tooltip};
use crate::bound::{Colour, Theme, colour};
use rune::El;
use rune_kit::Palette;

/// The kit of `theme` with the roles a variant changes: its fill, the fill under the pointer, the fill while held, and its ink.
/// Every other role stays the shared one.
pub(crate) fn tinted(k: &Kit, fill: Colour, hover: Colour, pressed: Colour, ink: Colour) -> Kit {
    let theme = theme_of(k);
    let c = |role| colour(theme, role);
    let mut k = k.clone();
    k.c = Palette {
        bg_button_neutral: c(fill),
        hover: c(hover),
        pressed: c(pressed),
        text_base: c(ink),
        icon_base: c(ink),
        ..k.c
    };
    k
}

/// The theme a kit was made for.
pub(crate) fn theme_of(k: &Kit) -> Theme {
    if k.dark { Theme::Dark } else { Theme::Light }
}

/// The accessible name of a control. A label that is empty or only spaces (text that came from a file reaches a control through
/// the app layer, U9) never stops the view: the control is named for what it is (`what`), so it still has a name in the
/// accessibility tree.
pub(crate) fn name(label: &str, what: &str) -> String {
    if label.trim().is_empty() {
        what.to_owned()
    } else {
        label.to_owned()
    }
}

/// Mounts what a page draws: gives Rune the tooltip look of the kit (`Cx::help_look`, once for the window) and puts the overlays a
/// control left in `layer` (a menu, a popover, a dialog, an open tooltip) above the page with `rune_kit::root`, as the kit requires.
///
/// It roots the page also when the layer is empty. That is not a detail: Rune hands the focus back to where it was when a dialog
/// opened by the path of that element, and a page that is rooted only while an overlay is open has another path for the same
/// control then, so the focus would be lost on the close (`tests/focus.rs` fails without it).
pub fn mount<S: 'static>(cx: &mut rune::Cx<S>, k: &Kit, page: El, layer: Vec<El>) -> El {
    cx.help_look(tooltip::look(k));
    rune_kit::root(page, layer)
}
