//! A labelled text field with an error state. The field shows the text the shell hands it (a `TextEdit` of the shell's state, which
//! Rune edits: keystrokes, caret and the input method's composition stay in it, E8.3.8) next to the text the app layer shows
//! (`value`), and reports a commit and a cancel; nothing is sent for a keystroke unless `on_change` asks for it, and no composition is handled here. The shell
//! turns a commit into `Action::Typed`.
//!
//! The contract, with the field keeping no state of its own:
//! - `on_change` is opt-in and reports each change of the text (a keystroke, a paste, a cut), for a field whose text the app layer
//!   follows as it is typed (a search, a name that has a check); it changes nothing of the contract below.
//! - A commit is reported when Return is pressed or the field is left, and only when the text in the edit is not `value`: an edit
//!   is committed once (once the app layer shows the committed text, the next Return or leaving finds no difference), passing
//!   through an untouched field commits nothing, and Return in one commits nothing (the web field's `change` does not fire either).
//! - Escape puts `value` back in the edit, reports a cancel, and so a cancel is never followed by a commit.
//! - A text that the app layer refuses stays different from `value`, so leaving the field commits it again: the app layer is asked
//!   once more, and the shell may put its text back instead.
use super::{Kit, State, name};
use crate::bound::{Colour as C, colour};
use rune::{El, LiveRegion};
use rune::{Key, KeyEvent, TextEdit, Tx, text};
use std::any::Any;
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

/// Where the edit lives in the shell's state `S`.
type Access<S> = Rc<dyn for<'a> Fn(&'a mut S) -> &'a mut TextEdit>;

/// How a commit of a field came (see [`Field::on_commit_how`]).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Commit {
    /// Return was pressed in the field.
    Return,
    /// The field was left.
    Leave,
}
pub struct Field {
    key: &'static str,
    label: String,
    label_shown: bool,
    value: String,
    edit: TextEdit,
    placeholder: String,
    help: Option<String>,
    error: Option<String>,
    size: FieldSize,
    state: State,
    wire: Vec<Edit>,
    /// The `Access<S>` of `on_edit`, kept as `Any` because the field is not generic over the state.
    access: Option<Rc<dyn Any>>,
}

impl Field {
    /// A field named `label` (shown above it, and its accessible name) that shows `edit`, while the app layer shows `value`.
    pub fn new(
        key: &'static str,
        label: impl Into<String>,
        value: impl Into<String>,
        edit: &TextEdit,
    ) -> Field {
        Field {
            key,
            label: name(&label.into(), "Field"),
            label_shown: true,
            value: value.into(),
            edit: edit.clone(),
            placeholder: String::new(),
            help: None,
            error: None,
            size: FieldSize::default(),
            state: State::Rest,
            wire: Vec::new(),
            access: None,
        }
    }
    placeholder!();
    /// Leave the label off the screen and keep it as the field's accessible name: for a field in a dense row that says what it is by
    /// where it stands (a search, a value beside the name of its variable).
    pub fn label_hidden(mut self) -> Self {
        self.label_shown = false;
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
    /// Where the edit lives in the shell's state: Rune writes the person's keystrokes there. Call it before `on_commit` and
    /// `on_cancel`, which read and reset the edit through it.
    pub fn on_edit<S: 'static>(
        mut self,
        f: impl for<'a> Fn(&'a mut S) -> &'a mut TextEdit + 'static,
    ) -> Self {
        let access: Access<S> = Rc::new(f);
        self.access = Some(Rc::new(access.clone()));
        self.wire
            .push(Box::new(move |i| i.on_edit(move |s: &mut S| access(s))));
        self
    }
    fn access<S: 'static>(&self) -> Access<S> {
        self.access
            .as_ref()
            .and_then(|a| a.downcast_ref::<Access<S>>())
            .expect("Field::on_edit with the same state comes before on_commit and on_cancel")
            .clone()
    }
    /// Called after each change of the text in the edit (a keystroke, a paste, a cut), before any commit. Call it after `on_edit`.
    pub fn on_change<S: 'static>(mut self, f: impl Fn(&mut S, &mut Tx) + 'static) -> Self {
        self.wire.push(Box::new(move |i| i.on_change(f)));
        self
    }
    /// Called when the person presses Return or leaves the field with text in the edit that is not `value`.
    pub fn on_commit<S: 'static>(self, f: impl Fn(&mut S, &mut Tx) + 'static) -> Self {
        self.on_commit_how(move |s, tx, _| f(s, tx))
    }
    /// [`Field::on_commit`] that also says how the commit came: a host that moves the focus after a commit does it for Return, and not
    /// for leaving the field, where the person has already put the focus somewhere.
    pub fn on_commit_how<S: 'static>(
        mut self,
        f: impl Fn(&mut S, &mut Tx, Commit) + 'static,
    ) -> Self {
        let (access, value, f) = (self.access::<S>(), self.value.clone(), Rc::new(f));
        let changed = Rc::new(move |s: &mut S| access(s).text != value);
        let (on_return, on_leave, changed_on_return, changed_on_leave) =
            (f.clone(), f, changed.clone(), changed);
        self.wire.push(Box::new(move |i| {
            i.on_submit(move |s: &mut S, tx: &mut Tx| {
                if changed_on_return(s) {
                    on_return(s, tx, Commit::Return);
                }
            })
            .on_blur(move |s: &mut S, tx: &mut Tx| {
                if changed_on_leave(s) {
                    on_leave(s, tx, Commit::Leave);
                }
            })
        }));
        self
    }
    /// Called when the person presses Escape in the field, after the field has put `value` back in the edit.
    pub fn on_cancel<S: 'static>(mut self, f: impl Fn(&mut S, &mut Tx) + 'static) -> Self {
        let (access, value) = (self.access::<S>(), self.value.clone());
        self.wire.push(Box::new(move |i| {
            i.on_key(move |s: &mut S, ev: &KeyEvent, tx: &mut Tx| {
                let cancel = ev.key == Key::Escape;
                if cancel {
                    access(s).replace_text(value.clone());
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
        let mut root = rune_kit::Field::new().control(input.build(&kit).key("box"));
        if self.label_shown {
            root = root.label(self.label);
        }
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
