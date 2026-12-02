//! A dialog: a modal surface in the middle of the window over a scrim, as the web `Dialog` draws it from the tokens (`surface`,
//! radius `lg`, the dialog shadow and the scrim colour, a title in `title` size semibold, a header padded one step of space). It holds
//! no state: whether it is open is the shell's, and it is mounted in the layer above the page (`controls::mount`).
//!
//! The focus rules are Rune's modal stack, which `tests/focus.rs` holds against the web copy's: the dialog traps the focus (Tab and
//! Shift+Tab cycle over its controls, and the page under it takes neither focus nor press), Escape and a press on the scrim ask for
//! the close, and when it closes the focus goes back to the control that had it when the dialog opened, also when what opened it was a
//! row of a menu that went away (then the menu's trigger). With a close handler the header has a close button, named "Close"; with
//! none the dialog is closed by its own controls only. A press on the scrim always asks for the close, and nothing disables it.
//!
//! Where the web copy differs: the panel has no `divider` border or header rule (the kit draws none), and its width is the kit's 480.

use super::menu::surface_kit_with;
use super::{Kit, name};
use crate::bound::{Colour as C, radius, space};
use rune::El;

/// A dialog named `title`; an empty title is the word "Dialog".
pub struct Dialog {
    key: &'static str,
    title: String,
    description: Option<String>,
    body: Vec<El>,
    open: bool,
    width: Option<f32>,
    close: Option<Box<dyn FnOnce(rune_kit::Dialog) -> rune_kit::Dialog>>,
}

impl Dialog {
    pub fn new(key: &'static str, title: impl Into<String>) -> Dialog {
        Dialog {
            key,
            title: name(&title.into(), "Dialog"),
            description: None,
            body: Vec::new(),
            open: false,
            width: None,
            close: None,
        }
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
    /// The width of the panel in points, where the kit's own is 480: for a dialog whose body is wider, such as a table.
    pub fn width(mut self, w: f32) -> Self {
        self.width = Some(w);
        self
    }
    /// The close button, Escape and a press on the scrim ask for the close.
    pub fn on_close<S: 'static>(mut self, f: impl Fn(&mut S) + Clone + 'static) -> Self {
        self.close = Some(Box::new(move |d| d.on_close(f)));
        self
    }

    /// The dialog goes in `layer` when it is open; there is nothing of it in the page.
    pub fn build(self, k: &Kit, layer: &mut Vec<El>) {
        let mut kit = surface_kit_with(k, C::Surface);
        kit.metrics.dialog = Some(rune_kit::DialogMetrics {
            radius: radius::LG,
            padding: space::S4,
            title: Some(crate::bound::text_style(
                crate::bound::font_size::TITLE,
                crate::bound::font_weight::SEMIBOLD,
            )),
        });
        let mut dialog = rune_kit::Dialog::new(self.key, self.title)
            .open(self.open)
            .fit();
        if let Some(d) = self.description {
            dialog = dialog.description(d);
        }
        if let Some(w) = self.width {
            dialog = dialog.width(w);
        }
        for child in self.body {
            dialog = dialog.child(child);
        }
        if let Some(close) = self.close {
            dialog = close(dialog);
        }
        dialog.build(&kit, layer);
    }
}

debug_builder!(Dialog);
