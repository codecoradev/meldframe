//! A square button that shows an icon only (ghost): a name is always given, because an icon says nothing to a screen reader (an empty label falls back to "Icon button").

use super::{Kit, State, name, tinted};
use crate::bound::{self, Colour as C};
use rune::{El, Icon, Tx};
use rune_kit::{ControlSize, IconButtonVariant};

/// An icon button, 24, 28, 32 or 36 square, whose label is its name and its tooltip. `pressed` makes it a toggle (`aria-pressed`) drawn selected: the `control` fill and a
/// hairline `border-strong` outline, because the fill alone is about 1.3:1 against a card (the web client's rule).
pub struct IconButton {
    key: &'static str,
    size: ControlSize,
    pressed: Option<bool>,
    state: State,
    inner: rune_kit::IconButton,
}

impl IconButton {
    pub fn new(key: &'static str, label: impl Into<String>, icon: &'static Icon) -> IconButton {
        let label = name(&label.into(), "Icon button");
        IconButton {
            key,
            inner: rune_kit::IconButton::new(icon).help(label),
            size: ControlSize::Regular,
            pressed: None,
            state: State::Rest,
        }
    }
    /// 24 (`Mini`), 28 (`Small`), 32 (`Regular`, the default) or 36 (`Large`) square.
    pub fn size(mut self, s: ControlSize) -> Self {
        self.size = s;
        self
    }
    /// A shortcut the tooltip shows after the label (`cmd+k` reads as the Command key and K).
    pub fn shortcut(mut self, s: impl Into<String>) -> Self {
        self.inner = self.inner.shortcut(s);
        self
    }
    pub fn pressed(mut self, on: bool) -> Self {
        self.pressed = Some(on);
        self
    }
    pub fn state(mut self, s: State) -> Self {
        self.state = s;
        self
    }
    disabled!();
    presses!();

    pub fn build(self, k: &Kit) -> El {
        let on = self.pressed == Some(true);
        let ink = if on { C::TextStrong } else { C::TextMuted };
        let kit = tinted(k, C::Control, C::Control, C::ControlSelected, ink);
        let mut e = self
            .inner
            .variant(IconButtonVariant::Ghost)
            .control_size(self.size)
            .state(self.state)
            .build(&kit)
            .key(self.key)
            .press_on_return();
        if let Some(on) = self.pressed {
            e = e.checked(on);
        }
        if on {
            e = e
                .fill(kit.c.bg_button_neutral)
                .border(bound::HAIRLINE, kit.c.border_strong);
        }
        e
    }
}

debug_builder!(IconButton);
