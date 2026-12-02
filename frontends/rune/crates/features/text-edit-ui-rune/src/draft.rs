//! The draft: the one thing the view keeps while a text is edited. It is a `rune::TextEdit`, which holds the text the person has
//! typed, the caret and selection, and the composition of an input method (the marked text, which is never part of `text`). It is
//! opened from `AppState::text_edit` and goes with it; what the edit comes to is the app layer's.

use crate::field::INPUT_KEY;
use meldframe_app::AppState;
use rune::TextEdit;

/// The draft of the edit that is open, and the node it belongs to.
#[derive(Debug, Default)]
pub struct TextUi {
    edit: TextEdit,
    id: Option<String>,
}

impl TextUi {
    /// Follow the app layer: a new edit (another node, or one after the last was closed) starts a draft with the text the app layer
    /// holds, all selected and focused, as the web copy's field opens; an edit still open on the same node keeps the draft; no
    /// edit drops it. Call it after every dispatch.
    pub fn sync(&mut self, state: &AppState) {
        match &state.text_edit {
            Some(open) if self.id.as_deref() != Some(open.id.as_str()) => {
                self.id = Some(open.id.clone());
                self.edit = opened(&open.text);
            }
            Some(_) => {}
            None => {
                if self.id.take().is_some() {
                    self.edit = TextEdit::default();
                }
            }
        }
    }

    /// The node the draft is for, none when no edit is open.
    pub fn id(&self) -> Option<&str> {
        self.id.as_deref()
    }

    /// Whether the element keyed `focused` is the field's editor of an edit that is open: a key typed there is text, and no command of
    /// the editor (the shell's answer to `KeyFocus::TextField`).
    pub fn owns_key(&self, focused: &str) -> bool {
        self.id.is_some() && focused == INPUT_KEY
    }

    /// The text typed so far, without the marked text of a composition that is not finished.
    pub fn text(&self) -> &str {
        &self.edit.text
    }

    /// The draft, where Rune writes the person's keystrokes: the accessor of the host's state returns it.
    pub fn edit_mut(&mut self) -> &mut TextEdit {
        &mut self.edit
    }

    /// The draft, for reading its caret and composition.
    pub fn edit(&self) -> &TextEdit {
        &self.edit
    }
}

/// A draft of `text` with all of it selected and the focus in it.
fn opened(text: &str) -> TextEdit {
    let mut edit = TextEdit::new(text);
    edit.anchor = 0;
    edit.focus = edit.text.len();
    edit.focused = true;
    edit
}
