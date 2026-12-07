//! A popover: a surface anchored under a trigger with an optional title (and a close button), an optional description and a body
//! the caller gives, in `surface-raised` with radius `lg`, the popover shadow and a width between 248 and 288 (DESIGN.md 5.1 has no
//! popover width; these are the sidebar's and the inspector's, the panel widths nearest the kit's 200 to 320). It holds no state:
//! whether it is open is the shell's, and it is mounted in the layer above the page (`controls::mount`). The close button, Escape
//! (from the trigger and from inside, which the kit's popover does not do) and a press outside ask for the close; opening takes no
//! focus, so the Tab order is the trigger and then the popover's controls, and the focus goes back to the trigger when it closes
//! (`tests/overlays.rs`). Two popovers on one page need two keys: the surface is anchored to its trigger, and the focus goes back to it,
//! by the key. The surface sits 4 points under the trigger with its start edge on the trigger's; `end_aligned` and `gutter` change that.

use super::menu::surface_kit;
use super::{Kit, name};
use rune::{El, Key, KeyEvent, Tx};
use rune_kit::{Placement, PopoverMetrics};
use std::rc::Rc;

/// A popover; `trigger` is built by the caller, as for a menu.
pub struct Popover {
    key: String,
    trigger: El,
    title: Option<String>,
    description: Option<String>,
    body: Vec<El>,
    open: bool,
    placement: Placement,
    gutter: Option<f32>,
    close: Option<Box<dyn FnOnce(rune_kit::Popover) -> rune_kit::Popover>>,
    /// Escape, for the trigger and the surface (the kit's popover is not modal and has no key of its own).
    escape: Option<Rc<dyn Fn(El) -> El>>,
    /// Makes the surface a modal (Tab stays in it, the page under it takes no focus or press) that closes as a press outside or
    /// Escape does; set by `on_close` and used only when `trapped` is called.
    modal: Option<Rc<dyn Fn(El) -> El>>,
    trapped: bool,
}

impl Popover {
    pub fn new(key: impl Into<String>, trigger: El) -> Popover {
        Popover {
            key: key.into(),
            trigger,
            title: None,
            description: None,
            body: Vec::new(),
            open: false,
            placement: Placement::BottomStart,
            gutter: None,
            close: None,
            escape: None,
            modal: None,
            trapped: false,
        }
    }
    /// The title, which is also the popover's name; with one the popover has a close button. An empty title is the word "Popover".
    pub fn title(mut self, t: impl Into<String>) -> Self {
        self.title = Some(name(&t.into(), "Popover"));
        self
    }
    description!();
    pub fn child(mut self, c: El) -> Self {
        self.body.push(c);
        self
    }
    pub fn open(mut self, o: bool) -> Self {
        self.open = o;
        self
    }
    /// The surface's end edge is on the trigger's end edge, where it would have its start edge on the start edge's (the web's
    /// `align="end"`).
    pub fn end_aligned(mut self) -> Self {
        self.placement = Placement::BottomEnd;
        self
    }
    /// The space between the trigger and the surface, in points (4 when this is not called).
    pub fn gutter(mut self, points: f32) -> Self {
        self.gutter = Some(points);
        self
    }
    /// Keep the focus inside the open surface, as a dialog does (and the web's popover): Tab and Shift+Tab go round its controls, the
    /// page under it takes neither focus nor press, and a press outside or Escape ask for the close. Opening then focuses the
    /// surface's first control unless the caller asks for another (`Tx::focus_when_shown`). Needs `on_close` or `on_close_tx`.
    pub fn trapped(mut self) -> Self {
        self.trapped = true;
        self
    }
    /// The close button and a press outside ask for the close.
    pub fn on_close<S: 'static>(mut self, f: impl Fn(&mut S) + Clone + 'static) -> Self {
        let on_modal = f.clone();
        self.modal = Some(Rc::new(move |e: El| e.modal(true, on_modal.clone())));
        let on_escape = f.clone();
        self.escape = Some(Rc::new(move |e: El| {
            let close = on_escape.clone();
            e.on_key(move |s: &mut S, ev: &KeyEvent, _: &mut Tx| {
                let escape = ev.key == Key::Escape;
                if escape {
                    close(s);
                }
                escape
            })
        }));
        self.close = Some(Box::new(move |p| p.on_close(f)));
        self
    }
    pub fn on_close_tx<S: 'static>(mut self, f: impl Fn(&mut S, &mut Tx) + 'static) -> Self {
        let f = Rc::new(f);
        let on_modal = f.clone();
        self.modal = Some(Rc::new(move |e: El| {
            let close = on_modal.clone();
            e.modal_tx(true, move |s: &mut S, tx: &mut Tx| close(s, tx))
        }));
        let on_escape = f.clone();
        self.escape = Some(Rc::new(move |e: El| {
            let close = on_escape.clone();
            e.on_key(move |s: &mut S, ev: &KeyEvent, tx: &mut Tx| {
                let escape = ev.key == Key::Escape;
                if escape {
                    close(s, tx);
                }
                escape
            })
        }));
        self.close = Some(Box::new(move |p| {
            p.on_close_tx(move |s: &mut S, tx: &mut Tx| f(s, tx))
        }));
        self
    }

    /// The trigger, which stays in the page, and the surface, which goes in `layer` when the popover is open.
    pub fn build(self, k: &Kit, layer: &mut Vec<El>) -> El {
        let mut kit = surface_kit(k);
        kit.metrics.popover = Some(PopoverMetrics {
            min_width: crate::bound::size::SIDEBAR,
            max_width: crate::bound::size::INSPECTOR,
        });
        let trigger = match &self.escape {
            Some(escape) if self.open => escape(self.trigger),
            _ => self.trigger,
        };
        let mut popover = rune_kit::Popover::new(self.key.clone())
            .trigger(trigger)
            .open(self.open)
            .placement(self.placement);
        if let Some(g) = self.gutter {
            popover = popover.gutter(g);
        }
        if let Some(t) = self.title {
            popover = popover.title(t);
        }
        if let Some(d) = self.description {
            popover = popover.description(d);
        }
        for child in self.body {
            popover = popover.child(child);
        }
        if let Some(close) = self.close {
            popover = close(popover);
        }
        let at = layer.len();
        let trigger = popover.build(&kit, layer);
        // Escape closes it from inside too: the surface is the last thing the kit mounted.
        if let (Some(escape), true) = (&self.escape, layer.len() > at) {
            let surface = layer.pop().expect("a surface");
            let surface = escape(surface);
            layer.push(match (&self.modal, self.trapped) {
                (Some(modal), true) => modal(surface),
                _ => surface,
            });
        }
        trigger
    }
}

impl std::fmt::Debug for Popover {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Popover")
            .field("key", &self.key)
            .finish_non_exhaustive()
    }
}
