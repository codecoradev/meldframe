//! What the cards, the tool bar and the headers press: the buttons of `meldframe-ui-rune` as they are on `develop`, given
//! the focus ring of the design and a pressed state where the control toggles. No control is written here. The tool bar of the
//! design has 36 point icon buttons with a tooltip, tabs and menus; those are kit controls that are not in
//! `meldframe-ui-rune` yet, so each place that waits for one says so, and swapping one in is a change of the call here.

use meldframe_app::Action;
use meldframe_ui_rune::bound::{Colour, Theme, colour, stroke};
use meldframe_ui_rune::button;
use rune::El;
use std::rc::Rc;

/// How the layout hands an action to the host: the host sends it to the app layer. The layout reads state and sends actions
/// and holds no rule (U2).
pub type Send<S> = Rc<dyn Fn(&mut S, Action)>;

/// The ring a keyboard focus draws around a control: the focus stroke at its offset in the selection colour.
pub(crate) fn ring(control: El, theme: Theme) -> El {
    control.focus_ring(
        stroke::FOCUS,
        stroke::FOCUS_OFFSET,
        colour(theme, Colour::Selection),
    )
}

/// A button that sends `action` when pressed (and does nothing when it cannot be used).
pub(crate) fn pressing<S: 'static>(
    send: &Send<S>,
    theme: Theme,
    key: &'static str,
    label: &'static str,
    enabled: bool,
    action: Action,
) -> El {
    let send = Rc::clone(send);
    ring(
        button(key, label, enabled, move |s: &mut S| {
            send(s, action.clone())
        }),
        theme,
    )
}

/// A button that is pressed in while `on`: told by the accessibility tree and by the selected fill.
pub(crate) fn toggle<S: 'static>(
    send: &Send<S>,
    theme: Theme,
    key: &'static str,
    label: &'static str,
    on: bool,
    action: Action,
) -> El {
    let b = pressing(send, theme, key, label, true, action).checked(on);
    if on {
        b.fill(colour(theme, Colour::ControlSelected))
    } else {
        b
    }
}
