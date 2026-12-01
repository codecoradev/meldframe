//! A popover: a surface anchored under a trigger with an optional title (and a close button), an optional description and a body
//! the caller gives, in `surface-raised` with radius `lg`, the popover shadow and a width between 248 and 288 (DESIGN.md 5.1 has no
//! popover width; these are the sidebar's and the inspector's, the panel widths nearest the kit's 200 to 320). It holds no state:
//! whether it is open is the shell's, and it is mounted in the layer above the page (`controls::mount`). The close button, Escape
//! (from the trigger and from inside, which the kit's popover does not do) and a press outside ask for the close; opening takes no
//! focus, so the Tab order is the trigger and then the popover's controls, and the focus goes back to the trigger when it closes
//! (`tests/overlays.rs`).

use super::menu::surface_kit;
use super::{Kit, name};
use rune::{El, Key, KeyEvent, Tx};
use rune_kit::{Placement, PopoverMetrics};
use std::rc::Rc;

/// A popover; `trigger` is built by the caller, as for a menu.
pub struct Popover {
    key: &'static str,
    trigger: El,
    title: Option<String>,
    description: Option<String>,
    body: Vec<El>,
    open: bool,
    close: Option<Box<dyn FnOnce(rune_kit::Popover) -> rune_kit::Popover>>,
    /// Escape, for the trigger and the surface (the kit's popover is not modal and has no key of its own).
    escape: Option<Rc<dyn Fn(El) -> El>>,
}

impl Popover {
    pub fn new(key: &'static str, trigger: El) -> Popover {
        Popover {
            key,
            trigger,
            title: None,
            description: None,
            body: Vec::new(),
            open: false,
            close: None,
            escape: None,
        }
    }
    /// The title, which is also the popover's name; with one the popover has a close button. An empty title is the word "Popover".
    pub fn title(mut self, t: impl Into<String>) -> Self {
        self.title = Some(name(&t.into(), "Popover"));
        self
    }
    pub fn description(mut self, d: impl Into<String>) -> Self {
        self.description = Some(d.into()).filter(|d| !d.trim().is_empty());
        self
    }
    pub fn child(mut self, c: El) -> Self {
        self.body.push(c);
        self
    }
    pub fn open(mut self, o: bool) -> Self {
        self.open = o;
        self
    }
    /// The close button and a press outside ask for the close.
    pub fn on_close<S: 'static>(mut self, f: impl Fn(&mut S) + Clone + 'static) -> Self {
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
        let mut popover = rune_kit::Popover::new(self.key)
            .trigger(trigger)
            .open(self.open)
            .placement(Placement::BottomStart);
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
            layer.push(escape(surface));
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
