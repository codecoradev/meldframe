//! A segmented control: one choice of a few, drawn as the web client's `Segmented` does from the tokens (a `field` track a step of
//! space in, the chosen segment filled with `control-selected` and a `border-strong` hairline in semibold strong text, the others in
//! muted text that lights under the pointer), and read as a radio group. The chosen segment alone is in the Tab order (when none is
//! chosen, because the value is one the control does not list, Rune makes the first the Tab stop, as the web's does), and the arrows,
//! Home and End move the focus over the segments that can be used and ask for the one the focus reaches, as the tabs do. A click,
//! Space and Return ask for a segment too. It holds no state: the chosen segment is given, and a press asks for another.
//!
//! (Rune reads the chosen segment's checked state from `focus_selected`, so the accessibility tree says checked for it alone.)
//!
//! A segment has an id (what the app layer is told, and what its key is made of: `<group key>-<id>`, never its place), the words it
//! shows and, when they do not say it, a name for a reader. A disabled segment is dimmed to the table's opacity, takes no focus and is
//! skipped.

use super::support::Pick;
use super::{Kit, State, name, theme_of};
use crate::bound::{self, Colour as C, HAIRLINE, colour, opacity, radius, size, space, stroke};
use rune::{Color, El, Orientation, row, text};

/// One segment of the control.
#[derive(Clone, Debug)]
pub struct Segment {
    id: String,
    shown: String,
    name: String,
    disabled: bool,
    state: State,
}

impl Segment {
    /// A segment whose id is what a press reports and whose words are what it shows (and, unless `named` says another, its name).
    pub fn new(id: impl Into<String>, shown: impl Into<String>) -> Segment {
        let shown = name(&shown.into(), "Option");
        Segment {
            id: id.into(),
            name: shown.clone(),
            shown,
            disabled: false,
            state: State::Rest,
        }
    }
    /// The name of the segment for a reader, where the words on it are not enough.
    pub fn named(mut self, n: impl Into<String>) -> Self {
        self.name = name(&n.into(), &self.shown);
        self
    }
    pub fn disabled(mut self, d: bool) -> Self {
        self.disabled = d;
        self
    }
    /// Force a visual state (a gallery, a golden).
    pub fn state(mut self, s: State) -> Self {
        self.state = s;
        self
    }
}

/// A segmented control named `label` (the name of its radio group) with `chosen` as the id of the chosen segment, or none.
pub struct Segmented {
    key: &'static str,
    label: String,
    segments: Vec<Segment>,
    chosen: Option<String>,
    pick: Option<Pick>,
}

impl Segmented {
    pub fn new(
        key: &'static str,
        label: impl Into<String>,
        segments: Vec<Segment>,
        chosen: Option<&str>,
    ) -> Segmented {
        Segmented {
            key,
            label: name(&label.into(), "Options"),
            segments,
            chosen: chosen.map(str::to_owned),
            pick: None,
        }
    }
    picks!();

    pub fn build(self, k: &Kit) -> El {
        let theme = theme_of(k);
        let c = |role| colour(theme, role);
        let ring = c(C::Selection);
        let n = self.segments.len();
        let mut group = row()
            .key(self.key)
            .role("radiogroup")
            .label(self.label)
            .orientation(Orientation::Horizontal)
            .focus_group()
            .w_full()
            .fill(c(C::Field))
            .radius(radius::MD)
            .padding(space::S1);
        for (i, segment) in self.segments.into_iter().enumerate() {
            let on = self.chosen.as_deref() == Some(segment.id.as_str());
            let usable = !segment.disabled && segment.state != State::Disabled;
            let lit = matches!(segment.state, State::Hover | State::Pressed);
            let (font, ink) = if on {
                (bound::label_strong(), c(C::TextStrong))
            } else {
                (bound::label(), c(if lit { C::Text } else { C::TextMuted }))
            };
            let mut label = text(segment.shown.clone())
                .key("label")
                .font(font)
                .color(ink)
                .a11y_hidden();
            if usable && !on && segment.state == State::Rest {
                label = label.group_color(c(C::Text));
            }
            let mut e = row()
                .key(format!("{}-{}", self.key, segment.id))
                .role("radio")
                .label(segment.name.clone())
                .focusable(usable)
                .focus_selected(on)
                .disabled(!usable)
                .position_in_set(i + 1, n)
                .h(size::CONTROL_MD)
                .grow(1.0)
                .min_w(0.0)
                .center()
                .radius(radius::SM)
                .border(
                    HAIRLINE,
                    if on {
                        c(C::BorderStrong)
                    } else {
                        Color::TRANSPARENT
                    },
                )
                .focus_ring(stroke::FOCUS, stroke::FOCUS_OFFSET, ring)
                .child(label);
            if on {
                e = e.fill(c(C::ControlSelected));
            }
            if segment.state == State::Focus {
                e = e.outline(stroke::FOCUS, stroke::FOCUS_OFFSET, ring);
            }
            if !usable {
                e = e.layer_opacity(opacity::DISABLED);
            }
            if let (true, Some(pick)) = (usable, &self.pick) {
                e = pick(&segment.id)(e);
            }
            group = group.child(e);
        }
        group
    }
}

impl std::fmt::Debug for Segmented {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Segmented")
            .field("key", &self.key)
            .finish_non_exhaustive()
    }
}
