//! A switch with its label: on or off, with the six states (`selected` is on).

use super::{Kit, State, name};
use crate::bound::{self, Colour as C, colour, size};
use rune::{El, Tx};
use rune_kit::ControlSize;

/// A switch. Space toggles it, as it does a native checkbox in the web client (Return does not). The state is the shell's: a
/// press asks for the change, and the next build shows what the app layer says.
pub struct Switch {
    key: &'static str,
    state: State,
    inner: rune_kit::Switch,
}

impl Switch {
    pub fn new(key: &'static str, label: impl Into<String>, on: bool) -> Switch {
        let label = name(&label.into(), "Switch");
        Switch {
            key,
            inner: rune_kit::Switch::new(on).label(label),
            state: State::Rest,
        }
    }
    pub fn state(mut self, s: State) -> Self {
        self.state = s;
        self
    }
    disabled!();
    /// Called with the press (and Space) that asks for the other value.
    pub fn on_toggle<S: 'static>(mut self, f: impl Fn(&mut S) + 'static) -> Self {
        self.inner = self.inner.on_toggle(f);
        self
    }
    pub fn on_toggle_tx<S: 'static>(mut self, f: impl Fn(&mut S, &mut Tx) + 'static) -> Self {
        self.inner = self.inner.on_toggle_tx(f);
        self
    }

    pub fn build(self, k: &Kit) -> El {
        let theme = super::theme_of(k);
        let mut kit = k.clone();
        // The label reads as the web's checkbox label does: secondary text at the small size, regular weight.
        kit.c.text_faint = colour(theme, C::TextSecondary);
        kit.ty.small = bound::text_style(bound::font_size::SMALL, bound::font_weight::REGULAR);
        // Off: `control` under the pointer `control-selected`; on: the accent, and the thumb is white.
        kit.c.layer_04 = colour(theme, C::Control);
        let e = self
            .inner
            .control_size(ControlSize::Regular)
            .state(self.state)
            .build(&kit);
        // The track is a step of space high: the hit area is the row, which is a control high.
        e.key(self.key).min_h(size::CONTROL_SM)
    }
}

debug_builder!(Switch);
