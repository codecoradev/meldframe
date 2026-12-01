//! A text button: primary, secondary, destructive or ghost, in three sizes, with the six states (DESIGN.md 5.1).

use super::{Kit, State, name, tinted};
use crate::bound::{self, Colour as C};
use rune::{El, Tx};
use rune_kit::{ButtonVariant, ControlSize};

/// What a button is for: primary (`accent-strong`, white text), secondary (`control`), destructive (`danger-strong`) or ghost (no
/// fill until the pointer is over it).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub enum Variant {
    Primary,
    #[default]
    Secondary,
    Destructive,
    Ghost,
}

/// 28 high for a row of a panel, 32 by default, 34 for a button that spans a panel or a dialog (DESIGN.md 5.1).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub enum Size {
    Small,
    #[default]
    Default,
    Wide,
}

/// A text button. The key is what a test finds it by; the label is what a person reads and what a screen reader says.
///
/// Return and Space both press it, as the web client's native button does (Rune presses a focused control with Space only and
/// gives Return to the window's default button; `El::press_on_return` is what makes the difference, see `AGENTS.md`).
pub struct Button {
    key: &'static str,
    variant: Variant,
    size: Size,
    toggle: Option<bool>,
    inner: rune_kit::Button,
    state: State,
}

impl Button {
    pub fn new(key: &'static str, label: impl Into<String>) -> Button {
        let label = name(&label.into(), "Button");
        Button {
            key,
            inner: rune_kit::Button::new(label),
            variant: Variant::default(),
            size: Size::default(),
            toggle: None,
            state: State::Rest,
        }
    }
    pub fn variant(mut self, v: Variant) -> Self {
        self.variant = v;
        self
    }
    pub fn size(mut self, s: Size) -> Self {
        self.size = s;
        self
    }
    /// A toggle: `aria-pressed`, drawn in the chip colours while on.
    pub fn toggle(mut self, on: bool) -> Self {
        self.toggle = Some(on);
        self
    }
    /// Force a visual state (a gallery, a golden); `Rest` lets the runtime drive hover, press and focus.
    pub fn state(mut self, s: State) -> Self {
        self.state = s;
        self
    }
    disabled!();
    presses!();

    pub fn build(self, k: &Kit) -> El {
        let on = self.toggle == Some(true);
        let (fill, hover, pressed, ink, strong) = match (on, self.variant) {
            (true, _) => (C::ChipBg, C::ChipBorder, C::ChipBorder, C::ChipText, true),
            (_, Variant::Primary) => (
                C::AccentStrong,
                C::AccentHover,
                C::AccentPressed,
                C::OnAccent,
                true,
            ),
            (_, Variant::Destructive) => (
                C::DangerStrong,
                C::DangerHover,
                C::DangerPressed,
                C::OnAccent,
                true,
            ),
            (_, Variant::Secondary) => (C::Control, C::ControlSelected, C::Field, C::Text, false),
            (_, Variant::Ghost) => (C::Control, C::Control, C::ControlSelected, C::Text, false),
        };
        let mut kit = tinted(k, fill, hover, pressed, ink);
        if strong {
            kit.ty.ui_medium = bound::label_strong();
        }
        let ghost = self.variant == Variant::Ghost && !on;
        let control = match self.size {
            Size::Small => ControlSize::Regular,
            Size::Default => ControlSize::Large,
            Size::Wide => ControlSize::ExtraLarge,
        };
        let variant = if ghost {
            ButtonVariant::Ghost
        } else {
            ButtonVariant::Neutral
        };
        let mut e = self
            .inner
            .variant(variant)
            .control_size(control)
            .state(self.state)
            .build(&kit)
            .key(self.key)
            .press_on_return();
        if let Some(on) = self.toggle {
            e = e.checked(on);
        }
        e
    }
}

debug_builder!(Button);
