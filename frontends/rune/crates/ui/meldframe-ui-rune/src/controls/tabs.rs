//! A tab list, as the web client's `Tabs` draws it: tabs of a control's height in a row, the selected one filled with `hairline` in
//! semibold strong text, the others in muted text that lights under the pointer, and an optional count badge. Rune's focus group
//! gives the keyboard: the selected tab alone is in the Tab order, and the arrows (Left and Right, wrapping), Home and End move the
//! focus over the tabs that can be used, and press the tab the focus reaches, so the selection follows the focus as the web list's does. A click, Space
//! and Return select the tab. A disabled tab is dimmed to the table's opacity, cannot be focused, and is skipped.

use super::{Kit, State, name, theme_of};
use crate::bound::{self, Colour as C, colour, opacity, radius, size, space, stroke};
use rune::{El, Orientation, el, row, text};
use std::rc::Rc;

/// The count on a tab.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub enum Badge {
    #[default]
    None,
    /// A count; zero draws nothing, as the web's does.
    Count(u32),
    /// A count that is not known, drawn as `?` and never as nothing or zero.
    Unknown,
}

/// One tab. The id is what the app layer is told when it is selected.
#[derive(Clone, Debug)]
pub struct Tab {
    id: String,
    label: String,
    badge: Badge,
    badge_label: Option<String>,
    disabled: bool,
    state: State,
}

impl Tab {
    pub fn new(id: impl Into<String>, label: impl Into<String>) -> Tab {
        Tab {
            id: id.into(),
            label: name(&label.into(), "Tab"),
            badge: Badge::None,
            badge_label: None,
            disabled: false,
            state: State::Rest,
        }
    }
    pub fn badge(mut self, b: Badge) -> Self {
        self.badge = b;
        self
    }
    /// What the badge counts, for a reader who does not see its colour: it follows the number in the tab's name.
    pub fn badge_label(mut self, l: impl Into<String>) -> Self {
        self.badge_label = Some(l.into()).filter(|l| !l.trim().is_empty());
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

    /// The accessible name: the label, the count, what it counts; an unknown count says so.
    fn accessible_name(&self) -> String {
        let what = self.badge_label.as_deref();
        match (self.badge, what) {
            (Badge::Count(n), Some(w)) if n > 0 => format!("{} {n} {w}", self.label),
            (Badge::Count(n), None) if n > 0 => format!("{} {n}", self.label),
            (Badge::Unknown, Some(w)) => format!("{} {w}: unknown", self.label),
            (Badge::Unknown, None) => format!("{}: unknown", self.label),
            _ => self.label.clone(),
        }
    }
}

type Pick = Rc<dyn Fn(&str) -> Box<dyn FnOnce(El) -> El>>;

/// A tab list named `label` with `selected` as the id of the selected tab.
pub struct Tabs {
    key: &'static str,
    label: String,
    tabs: Vec<Tab>,
    selected: String,
    pick: Option<Pick>,
}

impl Tabs {
    pub fn new(
        key: &'static str,
        label: impl Into<String>,
        tabs: Vec<Tab>,
        selected: impl Into<String>,
    ) -> Tabs {
        Tabs {
            key,
            label: name(&label.into(), "Tabs"),
            tabs,
            selected: selected.into(),
            pick: None,
        }
    }
    /// Called with the id of the tab a click, a key or a move of the focus by key selects, once for each.
    pub fn on_select<S: 'static>(mut self, f: impl Fn(&mut S, &str) + 'static) -> Self {
        let f = Rc::new(f);
        self.pick = Some(Rc::new(move |id: &str| {
            let (press, id) = (f.clone(), id.to_owned());
            // Rune's focus group presses a tab as the focus reaches it by an arrow, Home or End, so the selection follows the
            // focus with no handler of the focus; Return and Space press it too.
            Box::new(move |e: El| e.press_on_return().on_press(move |s: &mut S| press(s, &id)))
        }));
        self
    }

    pub fn build(self, k: &Kit) -> El {
        let theme = theme_of(k);
        let c = |role| colour(theme, role);
        // The ring of keyboard focus and the one a forced focus draws are one colour, so the pixels of the second prove the first.
        let ring = c(C::Selection);
        let n = self.tabs.len();
        let mut list = row()
            .key(self.key)
            .role("tablist")
            .label(self.label)
            .orientation(Orientation::Horizontal)
            .focus_group()
            .gap(space::S1);
        for (i, tab) in self.tabs.into_iter().enumerate() {
            let on = tab.id == self.selected;
            let usable = !tab.disabled && tab.state != State::Disabled;
            let lit = tab.state == State::Hover || tab.state == State::Pressed;
            let (font, ink) = if on {
                (bound::label_strong(), c(C::TextStrong))
            } else {
                (bound::label(), c(if lit { C::Text } else { C::TextMuted }))
            };
            let hovers = usable && !on && tab.state == State::Rest;
            let mut label = text(tab.label.clone())
                .key("label")
                .font(font)
                .color(ink)
                .a11y_hidden();
            if hovers {
                label = label.group_color(c(C::Text));
            }
            let mut e = row()
                .key(format!("tab-{}", tab.id))
                .role("tab")
                .label(tab.accessible_name())
                .focusable(usable)
                .focus_selected(on)
                .disabled(!usable)
                .position_in_set(i + 1, n)
                .h(size::CONTROL_MD)
                .px(space::S3)
                .gap(space::S2)
                .center()
                .radius(radius::MD)
                .child(label);
            if on {
                e = e.fill(c(C::Hairline));
            }
            match tab.badge {
                Badge::Count(n) if n > 0 => e = e.child(badge(&c, n.to_string())),
                Badge::Unknown => e = e.child(badge(&c, "?".to_owned())),
                _ => {}
            }
            e = e.focus_ring(stroke::FOCUS, stroke::FOCUS_OFFSET, ring);
            if tab.state == State::Focus {
                e = e.outline(stroke::FOCUS, stroke::FOCUS_OFFSET, ring);
            }
            if !usable {
                e = e.layer_opacity(opacity::DISABLED);
            }
            if let (true, Some(pick)) = (usable, &self.pick) {
                e = pick(&tab.id)(e);
            }
            list = list.child(e);
        }
        list
    }
}

/// The count: a pill in `accent-strong`, caption size in bold `on-accent` (the badge is part of the tab's name, so it stays out of
/// the tree).
fn badge(c: &impl Fn(C) -> rune::Color, words: String) -> El {
    el().key("badge")
        .px(space::S2)
        .radius(radius::PILL)
        .fill(c(C::AccentStrong))
        .a11y_hidden()
        .child(text(words).font(bound::caption()).color(c(C::OnAccent)))
}

impl std::fmt::Debug for Tabs {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Tabs")
            .field("key", &self.key)
            .finish_non_exhaustive()
    }
}
