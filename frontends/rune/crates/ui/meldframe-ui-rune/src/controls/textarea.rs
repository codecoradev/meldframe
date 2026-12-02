//! A labelled multi-line text field: the web's `textarea` of a dialog (the `field` fill, the mono face at the small size, a step of space
//! of padding) with its label above it, on the kit's `TextArea`.
//!
//! As the single-line [`Field`](super::Field), it shows the text of a `TextEdit` the shell hands it (keystrokes, caret and the input
//! method's composition stay in the edit) and holds no state of the product. It has no commit: Return inserts a line break, so the
//! text is read by whoever owns the edit when a button asks for it, and what the owner may want to know as the text changes is
//! `on_change`.

use super::{Kit, State, name, theme_of};
use crate::bound::{self, Colour as C, colour, space};
use rune::{El, TextEdit, Tx};
use rune_kit::TextAreaMetrics;

type Edit = Box<dyn FnOnce(rune_kit::TextArea) -> rune_kit::TextArea>;

/// A multi-line field named `label` that shows `edit`.
pub struct TextArea {
    key: &'static str,
    label: String,
    edit: TextEdit,
    placeholder: String,
    rows: usize,
    state: State,
    wire: Vec<Edit>,
}

impl TextArea {
    /// A field named `label` (shown above it, and its accessible name; an empty label is the word "Text").
    pub fn new(key: &'static str, label: impl Into<String>, edit: &TextEdit) -> TextArea {
        TextArea {
            key,
            label: name(&label.into(), "Text"),
            edit: edit.clone(),
            placeholder: String::new(),
            rows: 4,
            state: State::Rest,
            wire: Vec::new(),
        }
    }
    placeholder!();
    /// How many lines tall the field is at least (the kit's own floor of 80 points still holds).
    pub fn rows(mut self, rows: usize) -> Self {
        self.rows = rows.max(1);
        self
    }
    pub fn state(mut self, s: State) -> Self {
        self.state = s;
        self
    }
    disabled!();
    /// Where the edit lives in the shell's state: Rune writes the person's keystrokes there.
    pub fn on_edit<S: 'static>(
        mut self,
        f: impl for<'a> Fn(&'a mut S) -> &'a mut TextEdit + 'static,
    ) -> Self {
        self.wire.push(Box::new(move |a| a.on_edit(f)));
        self
    }
    /// Called after each change of the text in the edit (a keystroke, a paste, a cut), so that an owner that keeps something that
    /// depends on the text (a result that is about it) can put it away.
    pub fn on_change<S: 'static>(mut self, f: impl Fn(&mut S, &mut Tx) + 'static) -> Self {
        self.wire.push(Box::new(move |a| a.on_change(f)));
        self
    }

    pub fn build(self, k: &Kit) -> El {
        let theme = theme_of(k);
        let mut kit = k.clone();
        kit.c.bg_base = colour(theme, C::Field);
        kit.c.hover = colour(theme, C::Control);
        kit.c.text_base = colour(theme, C::Text);
        kit.c.text_faint = colour(theme, C::TextMuted);
        kit.metrics.text_area = Some(TextAreaMetrics {
            style: bound::mono(),
            padding: space::S3,
        });
        let mut area = rune_kit::TextArea::new(&self.edit)
            .label(self.label.clone())
            .placeholder(self.placeholder)
            .rows(self.rows)
            .width(None)
            .state(self.state);
        for wire in self.wire {
            area = wire(area);
        }
        rune_kit::Field::new()
            .label(self.label)
            .control(area.build(&kit).key("box"))
            .build(&kit)
            .key(self.key)
    }
}

debug_builder!(TextArea);
