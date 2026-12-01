//! The controls the Rune views share, on `rune-kit` (E8.3.1): a button, an icon button, a field, a switch, tabs, a tooltip, a menu and a popover. Each is a builder
//! that ends in `build(&kit) -> El` with the kit of `bound::kit(theme)`; none reads a colour, size or duration of its own, and
//! none holds state of the product (U2): a control is given what it shows and what a press or a commit does.
//!
//! The six states of `/?states` (default, hover, pressed, focus, disabled, selected) are the live ones of the runtime (the pointer
//! over it, held down, keyboard focus) and, for a gallery or a golden, the forced ones (`State`): `selected` is a toggle button
//! that is on, an icon button that is pressed, and a switch that is on. A control has a name and a role in the accessibility
//! tree (an empty label falls back to the control's own word), and a hit area of 24 points or more.

/// `Debug` for a builder that holds closures: its name and its key.
macro_rules! debug_builder {
    ($($ty:ident),*) => {$(
        impl std::fmt::Debug for $ty {
            fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
                f.debug_struct(stringify!($ty)).field("key", &self.key).finish_non_exhaustive()
            }
        }
    )*};
}

/// `disabled` of a builder that has a `state` field.
macro_rules! disabled {
    () => {
        pub fn disabled(self, d: bool) -> Self {
            if d { self.state(State::Disabled) } else { self }
        }
    };
}

/// `on_press` and `on_press_tx` of a builder that forwards them to the kit's own, in its `inner` field.
macro_rules! presses {
    () => {
        pub fn on_press<S: 'static>(mut self, f: impl Fn(&mut S) + 'static) -> Self {
            self.inner = self.inner.on_press(f);
            self
        }
        pub fn on_press_tx<S: 'static>(mut self, f: impl Fn(&mut S, &mut Tx) + 'static) -> Self {
            self.inner = self.inner.on_press_tx(f);
            self
        }
    };
}

mod button;
mod field;
mod icon_button;
mod menu;
mod popover;
mod switch;
mod tabs;
pub mod tooltip;

pub use button::{Button, Size, Variant};
pub use field::{Field, FieldSize};
pub use icon_button::IconButton;
pub use menu::{Item as MenuItem, Menu};
pub use popover::Popover;
pub use rune_kit::{Kit, State};
pub use switch::Switch;
pub use tabs::{Badge, Tab, Tabs};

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

/// Mounts what a page draws: gives Rune the tooltip look of the kit (`Cx::help_look`, once for the window) and, when a control left
/// an overlay in `layer` (a menu, a popover, a dialog, an open tooltip), puts the overlays above the page with `rune_kit::root`, as
/// the kit requires. With no overlay the page is returned as it is.
pub fn mount<S: 'static>(cx: &mut rune::Cx<S>, k: &Kit, page: El, layer: Vec<El>) -> El {
    cx.help_look(tooltip::look(k));
    if layer.is_empty() {
        page
    } else {
        rune_kit::root(page, layer)
    }
}
