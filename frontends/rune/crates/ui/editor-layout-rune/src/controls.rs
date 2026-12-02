//! What the cards, the tool bar and the headers press: the text button of `meldframe-ui-rune` (`controls::Button`, on `rune-kit`:
//! its six states, its focus ring from the table, its name and role), small (28 points high), and a toggle where the control
//! is on or off. No control is written here. The tool bar of the design has 36 point icon buttons with a tooltip, tabs and menus:
//! the icon button exists in the kit, but it draws a glyph and the kit has no icon set to draw the tools with, and the tabs and
//! the menus are not in the kit yet, so each place that waits for one says so.

use meldframe_app::Action;
use meldframe_ui_rune::bound::{Theme, kit};
use meldframe_ui_rune::controls::{Button, Size};
use rune::El;
use std::rc::Rc;

/// How the layout hands an action to the host: the host sends it to the app layer. The layout reads state and sends actions
/// and holds no rule (U2).
pub type Send<S> = Rc<dyn Fn(&mut S, Action)>;

/// A button that sends `action` when pressed (and does nothing when it cannot be used). Space and Return both press it.
pub(crate) fn pressing<S: 'static>(
    send: &Send<S>,
    theme: Theme,
    key: &'static str,
    label: &'static str,
    enabled: bool,
    action: Action,
) -> El {
    let send = Rc::clone(send);
    Button::new(key, label)
        .size(Size::Small)
        .disabled(!enabled)
        .on_press(move |s: &mut S| send(s, action.clone()))
        .build(&kit(theme))
}

/// A button that is pressed in while `on`: told by the accessibility tree (`aria-pressed`) and by the chip colours. The kit's
/// `Button` has a toggle (pressed) and no expanded state, so the toggle of a card, which says whether the card is shown, is a
/// pressed toggle too, and a screen reader reads it as one, where `aria-expanded` would be closer; the kit has none to give.
pub(crate) fn toggle<S: 'static>(
    send: &Send<S>,
    theme: Theme,
    key: &'static str,
    label: &'static str,
    on: bool,
    action: Action,
) -> El {
    let send = Rc::clone(send);
    Button::new(key, label)
        .size(Size::Small)
        .toggle(on)
        .on_press(move |s: &mut S| send(s, action.clone()))
        .build(&kit(theme))
}
