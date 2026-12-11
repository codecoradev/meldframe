//! What the cards, the tool bar and the headers press: the text button of `meldframe-ui-rune` (`controls::Button`, on `rune-kit`:
//! its six states, its focus ring from the table, its name and role), small (28 points high), as a toggle where the control is on
//! or off, and the icon button of the same crate (`controls::IconButton`) with a glyph of `meldframe_ui_rune::icons` for the tool bar
//! and the corners. No control is written here.

use crate::menus::MenuId;
use meldframe_app::Action;
use meldframe_ui_rune::bound::{Theme, shared_kit};
use meldframe_ui_rune::controls::{ControlSize, IconButton};
use rune::{El, Icon, Tx};
use std::rc::Rc;

/// How the layout hands an action to the host: the host sends it to the app layer. The layout reads state and sends actions
/// and holds no rule (U2).
pub type Send<S> = Rc<dyn Fn(&mut S, Action)>;

/// What the layout asks of the host beyond an [`Action`]: the open menu and the theme are the shell's own, and a menu row runs an
/// entry of the app layer's catalogue, which is a host call (a new frame is centred on the middle of what the canvas shows). They
/// are plain functions, so the layout stays a function of its inputs and holds no state.
pub struct Hooks<S> {
    /// Open the menu (`Some`) or close the open one (`None`).
    pub set_menu: fn(&mut S, Option<MenuId>),
    /// Run the entry of the palette's catalogue with this id (`State::run_palette` in the shell).
    pub run: fn(&mut S, &str),
    /// Switch between the dark and the light theme.
    pub toggle_theme: fn(&mut S),
}

impl<S> Clone for Hooks<S> {
    fn clone(&self) -> Self {
        *self
    }
}

impl<S> Copy for Hooks<S> {}

impl<S> std::fmt::Debug for Hooks<S> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Hooks").finish_non_exhaustive()
    }
}

/// The icon toggle of a card header, the web copy's `IconButton` with the panel glyph: pressed while the card is shown (the kit's
/// `Button` has a toggle and no expanded state, so the pressed state is how a screen reader is told the card is shown), and the same
/// focus hand-back, because the card folds or opens into another form that carries the same toggle at another place in the tree and
/// Rune keeps the focus by the path of an element.
pub(crate) fn icon_toggle<S: 'static>(
    send: &Send<S>,
    theme: Theme,
    key: &'static str,
    label: &'static str,
    icon: &'static Icon,
    on: bool,
    action: Action,
) -> El {
    let send = Rc::clone(send);
    IconButton::new(key, label, icon)
        .size(ControlSize::Regular)
        .pressed(on)
        .on_press_tx(move |s: &mut S, tx: &mut Tx| {
            send(s, action.clone());
            // The card folds or opens into another form that carries the same toggle at another place in the tree, and Rune keeps the
            // focus by the path of an element, so the focus would fall to the next control. A web toggle stays focused: ask for it
            // again once the change is on screen, with the ring when the keyboard had it showing.
            let ring = tx.focus_visible();
            tx.focus(key, ring);
        })
        .build(&shared_kit(theme))
}

/// An icon button of `size` that sends `action` when pressed: the glyph, the name that is also its tooltip, and the key the app
/// layer's table gives for it (written for the platform) after the name. `on` makes it a toggle (`aria-pressed`) and `enabled`
/// false switches it off.
#[allow(clippy::too_many_arguments)]
pub(crate) fn glyph<S: 'static>(
    send: &Send<S>,
    theme: Theme,
    key: &'static str,
    label: &'static str,
    icon: &'static Icon,
    size: ControlSize,
    shortcut: Option<&str>,
    on: Option<bool>,
    enabled: bool,
    action: Action,
) -> El {
    let send = Rc::clone(send);
    let mut button = IconButton::new(key, label, icon)
        .size(size)
        .disabled(!enabled)
        .on_press(move |s: &mut S| send(s, action.clone()));
    if let Some(s) = shortcut {
        button = button.shortcut(s);
    }
    if let Some(on) = on {
        button = button.pressed(on);
    }
    button.build(&shared_kit(theme))
}
