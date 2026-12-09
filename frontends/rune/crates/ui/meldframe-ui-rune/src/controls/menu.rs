//! A menu behind a trigger, as the web `Menu` draws it: rows 32 high (`control-lg`) with a label and an optional shortcut, a
//! disabled row dimmed and out of the arrow order, a surface in `surface-raised` with radius `lg`, a hairline edge, the popover
//! shadow and a width of at least 192, opening under its trigger. It holds no state: whether it is open is the shell's (`open`,
//! `on_close`), a row calls `on_select`, and the menu is mounted in the layer above the page (`controls::mount`).
//!
//! The keyboard and the focus are Rune's modal stack: the menu takes the focus when it opens, the Up and Down arrows move over the
//! rows (and wrap), Escape and a press outside ask for the close, and the focus goes back to the trigger when the menu goes (`tests/overlays.rs`).
//! Where the web copy differs: the edge is `menu-border` at half strength (the kit draws it with half the alpha of one colour), a
//! shortcut is in the caption face and not the mono one, and a row has 12 points of padding at its start and 6 at its end where the
//! web's has 12 and 12 (the kit writes both in its own source). The surface is at least 192 wide, as the web's is; whether a longer
//! label widens it as the web's does is not tested (`tests/overlays.rs` has no case for it).

use super::{Kit, State, name, theme_of};
use crate::bound::{Colour as C, HAIRLINE, colour, radius, size, space};
use rune::{El, Tx};
pub use rune_kit::Placement;
use rune_kit::{MenuItem, PopupRowMetrics};

/// The least width of the surface: six control heights, as the web's `min-w-48`.
const MIN_WIDTH: f32 = 6.0 * size::CONTROL_LG;

/// A row. The id is the key of its element, and the label is its name.
pub struct Item {
    key: &'static str,
    inner: MenuItem,
}

impl Item {
    pub fn new(id: &'static str, label: impl Into<String>) -> Item {
        let label = name(&label.into(), "Menu item");
        Item {
            key: id,
            inner: MenuItem::new(label).key(id),
        }
    }
    /// A shortcut shown at the end of the row (`cmd+r` reads as the platform's keys, as a tooltip's does).
    pub fn shortcut(mut self, s: impl Into<String>) -> Self {
        self.inner = self
            .inner
            .shortcut(super::tooltip::words("", Some(&s.into())).trim().to_owned());
        self
    }
    /// A row that cannot be used: dimmed, named, and out of the arrow order.
    pub fn disabled(mut self, d: bool) -> Self {
        self.inner = self.inner.disabled(d);
        self
    }
    /// Force a visual state (`Hover` paints the highlighted row).
    pub fn state(mut self, s: State) -> Self {
        self.inner = self.inner.state(s);
        self
    }
    /// Called when the row is picked by a press or a key; the shell closes the menu there.
    pub fn on_select<S: 'static>(mut self, f: impl Fn(&mut S) + 'static) -> Self {
        self.inner = self.inner.on_select(f);
        self
    }
    pub fn on_select_tx<S: 'static>(mut self, f: impl Fn(&mut S, &mut Tx) + 'static) -> Self {
        self.inner = self.inner.on_select_tx(f);
        self
    }
}

/// The menu: `trigger` is the control that opens it, built by the caller (an `IconButton` or a `Button`, which names it).
pub struct Menu {
    key: &'static str,
    label: String,
    trigger: El,
    items: Vec<Item>,
    open: bool,
    placement: Placement,
    close: Option<Box<dyn FnOnce(rune_kit::Menu) -> rune_kit::Menu>>,
}

impl Menu {
    /// The key of the element that holds the rows of the open menu `key`: the focus is inside it (`Tx::focus_within`) while a row has
    /// it. A shell that must tell "a menu is open" from the rest of the page asks for the focus there, because the app layer does not
    /// know a menu (its open state is the component library's).
    pub fn surface_key(key: &str) -> String {
        format!("{key}-menu")
    }

    pub fn new(key: &'static str, label: impl Into<String>, trigger: El) -> Menu {
        Menu {
            key,
            label: name(&label.into(), "Menu"),
            trigger,
            items: Vec::new(),
            open: false,
            placement: Placement::BottomStart,
            close: None,
        }
    }
    pub fn item(mut self, i: Item) -> Self {
        self.items.push(i);
        self
    }
    pub fn open(mut self, o: bool) -> Self {
        self.open = o;
        self
    }
    /// Where the surface opens against its trigger: under it, aligned to its start edge, unless set (a trigger at the bottom of the
    /// window, such as the tool bar's, opens upward).
    pub fn placement(mut self, p: Placement) -> Self {
        self.placement = p;
        self
    }
    /// Escape and a press outside the menu ask for the close.
    pub fn on_close<S: 'static>(mut self, f: impl Fn(&mut S) + 'static) -> Self {
        self.close = Some(Box::new(move |m| m.on_close(f)));
        self
    }
    pub fn on_close_tx<S: 'static>(mut self, f: impl Fn(&mut S, &mut Tx) + 'static) -> Self {
        self.close = Some(Box::new(move |m| m.on_close_tx(f)));
        self
    }

    /// The trigger, which stays in the page, and the surface, which goes in `layer` when the menu is open.
    pub fn build(self, k: &Kit, layer: &mut Vec<El>) -> El {
        let kit = surface_kit(k);
        let mut menu = rune_kit::Menu::new(self.key)
            .label(self.label)
            .trigger(self.trigger)
            .open(self.open)
            .placement(self.placement)
            .gutter(space::S2)
            .min_width(MIN_WIDTH)
            .padding(space::S1)
            .inner_border(HAIRLINE);
        for item in self.items {
            menu = menu.item(item.inner);
        }
        if let Some(close) = self.close {
            menu = close(menu);
        }
        menu.build(&kit, layer)
    }
}

/// The kit of the surface of a menu or a popover: `surface-raised` and radius `lg` (the kit's `layer-01` and `md`), the row
/// highlight `control`, the edge `menu-border` and the popover shadow.
pub(super) fn surface_kit(k: &Kit) -> Kit {
    surface_kit_with(k, C::SurfaceRaised)
}

/// [`surface_kit`] with another fill for the surface (a dialog's is `surface`).
pub(super) fn surface_kit_with(k: &Kit, fill: C) -> Kit {
    let theme = theme_of(k);
    let c = |role| colour(theme, role);
    let mut kit = k.clone();
    kit.c.layer_01 = c(fill);
    kit.c.hover = c(C::Control);
    kit.c.pressed = c(C::ControlSelected);
    kit.c.std_border = c(C::MenuBorder);
    kit.c.text_faint = c(C::TextMuted);
    kit.radius.md = radius::LG;
    // A row is a control high (the kit's own is 28, and a menu row of the web is `control-lg`).
    kit.metrics.popup_row = Some(PopupRowMetrics {
        height: size::CONTROL_LG,
        radius: radius::SM,
    });
    kit.elevation.floating = k.elevation.md.clone();
    kit
}

debug_builder!(Item);

impl std::fmt::Debug for Menu {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Menu")
            .field("key", &self.key)
            .finish_non_exhaustive()
    }
}
