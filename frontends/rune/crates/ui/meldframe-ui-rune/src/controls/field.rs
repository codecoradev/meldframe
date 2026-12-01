//! A labelled text field with an error state. The field shows the text the shell hands it (a `TextEdit` of the shell's state, which
//! Rune edits: keystrokes, caret and the input method's composition stay in it, E8.3.8) and reports only a commit: Return or
//! leaving the field, or a cancel with Escape. The shell turns a commit into `Action::Typed`; nothing is sent for a keystroke, and
//! no composition is handled here.

use super::{Kit, State, name};
use crate::bound::{Colour as C, colour};
use rune::{El, LiveRegion};
use rune::{Key, KeyEvent, TextEdit, Tx, text};
use std::rc::Rc;

/// 28 for a dense row, 32 by default, 34 for a field that spans a dialog (the three heights of `DESIGN.md` 5.1).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub enum FieldSize {
    Dense,
    #[default]
    Default,
    Wide,
}

type Edit = Box<dyn FnOnce(rune_kit::TextInput) -> rune_kit::TextInput>;

pub struct Field {
    key: &'static str,
    label: String,
    edit: TextEdit,
    placeholder: String,
    help: Option<String>,
    error: Option<String>,
    size: FieldSize,
    state: State,
    wire: Vec<Edit>,
}

impl Field {
    /// A field named `label` (shown above it, and its accessible name) that shows `edit`.
    pub fn new(key: &'static str, label: impl Into<String>, edit: &TextEdit) -> Field {
        Field {
            key,
            label: name(&label.into(), "Field"),
            edit: edit.clone(),
            placeholder: String::new(),
            help: None,
            error: None,
            size: FieldSize::default(),
            state: State::Rest,
            wire: Vec::new(),
        }
    }
    /// Shown while the field is empty, such as `Mixed` for a value the parts of a whole do not share.
    pub fn placeholder(mut self, p: impl Into<String>) -> Self {
        self.placeholder = p.into();
        self
    }
    /// A line of help under the field, read as its description.
    pub fn help(mut self, h: impl Into<String>) -> Self {
        self.help = Some(h.into());
        self
    }
    /// The words of an error: the field is drawn in the danger colours, the words appear under it and are announced, and they are
    /// the field's description. The text is given, already safe to show (U9).
    pub fn error(mut self, e: impl Into<String>) -> Self {
        self.error = Some(e.into()).filter(|e| !e.is_empty());
        self
    }
    pub fn size(mut self, s: FieldSize) -> Self {
        self.size = s;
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
        self.wire.push(Box::new(move |i| i.on_edit(f)));
        self
    }
    /// Called with the typed text in the state's edit when the person presses Return or leaves the field.
    pub fn on_commit<S: 'static>(mut self, f: impl Fn(&mut S, &mut Tx) + 'static) -> Self {
        let f = Rc::new(f);
        let on_return = f.clone();
        self.wire.push(Box::new(move |i| {
            i.on_submit(move |s: &mut S, tx: &mut Tx| on_return(s, tx))
                .on_blur(move |s: &mut S, tx: &mut Tx| f(s, tx))
        }));
        self
    }
    /// Called when the person presses Escape in the field: the shell puts the app layer's text back in the edit.
    pub fn on_cancel<S: 'static>(mut self, f: impl Fn(&mut S, &mut Tx) + 'static) -> Self {
        self.wire.push(Box::new(move |i| {
            i.on_key(move |s: &mut S, ev: &KeyEvent, tx: &mut Tx| {
                let cancel = ev.key == Key::Escape;
                if cancel {
                    f(s, tx);
                }
                cancel
            })
        }));
        self
    }

    pub fn build(self, k: &Kit) -> El {
        let theme = super::theme_of(k);
        let mut kit = k.clone();
        let invalid = self.error.is_some();
        kit.c.bg_base = colour(theme, if invalid { C::DangerBg } else { C::Field });
        kit.c.hover = colour(theme, C::Control);
        kit.c.text_base = colour(theme, C::Text);
        kit.c.text_faint = colour(theme, C::TextMuted);
        let mut input = rune_kit::TextInput::new(&self.edit)
            .label(self.label.clone())
            .placeholder(self.placeholder)
            .width(None)
            .state(self.state)
            .invalid(invalid);
        let described = match (&self.help, &self.error) {
            (_, Some(e)) | (Some(e), None) => Some(e.clone()),
            (None, None) => None,
        };
        if let Some(d) = described {
            input = input.description(d);
        }
        if self.size != FieldSize::Default {
            let m = kit
                .metrics
                .field
                .expect("the kit of the table sets its field");
            let height = if self.size == FieldSize::Dense {
                crate::bound::size::CONTROL_MD
            } else {
                m.large_height
            };
            input = input.height(height);
        }
        for wire in self.wire {
            input = wire(input);
        }
        let mut root = rune_kit::Field::new()
            .label(self.label)
            .control(input.build(&kit).key("box"));
        if let Some(h) = self.help {
            root = root.suffix(h);
        }
        let mut root = root.build(&kit).key(self.key);
        if let Some(e) = self.error {
            let ink = colour(theme, C::DangerText);
            root = root.child(
                text(e)
                    .key("error")
                    .font(crate::bound::text_style(
                        crate::bound::font_size::CAPTION,
                        crate::bound::font_weight::MEDIUM,
                    ))
                    .color(ink)
                    .wrap()
                    .w_full()
                    .live_region(LiveRegion::Assertive),
            );
        }
        root
    }
}

debug_builder!(Field);
