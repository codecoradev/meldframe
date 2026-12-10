//! What the page remembers (the draft of the title being edited), what a control asks the host for, and what the page draws.
//!
//! The page holds nothing else: which rows there are, which row is being renamed, whether a question waits, the refusal and whether the
//! open file is gone are the app layer's (`AppState::files`). The draft is the shell's `TextEdit`: keystrokes, caret and the input
//! method's composition stay in it, and a commit sends the text as it is typed (the app layer trims it, holds it to its limits and
//! decides that nothing changes).

use meldframe_app::{Action, FilesOp, FilesState};
use meldframe_ui_rune::bound::Theme;
use rune::TextEdit;
use std::rc::Rc;

/// What a control of the page asks the host for: a step of the page for the app layer.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Out {
    Op(FilesOp),
}

impl Out {
    /// The action the host dispatches for this press.
    pub fn action(self) -> Action {
        match self {
            Out::Op(op) => Action::Files { op },
        }
    }
}

/// How the page hands a request to the host.
pub type Send<S> = Rc<dyn Fn(&mut S, Out)>;

/// The view state of the page: the draft of the title that is being edited, which follows the app layer after every dispatch.
#[derive(Debug, Default)]
pub struct FilesUi {
    /// The text of the field: what the person is typing.
    pub(crate) edit: TextEdit,
    /// The row the draft was made for, so that a new row being renamed starts from its own title.
    editing: Option<String>,
}

impl FilesUi {
    /// Bring the draft in step with the app layer: a row that has just begun to be renamed starts with its own title, and the draft of a
    /// row that is no longer being renamed goes. The host calls it after every dispatch.
    pub fn sync(&mut self, files: &FilesState) {
        match &files.renaming {
            Some(id) if self.editing.as_deref() != Some(id.as_str()) => {
                let title = files
                    .rows
                    .iter()
                    .find(|r| r.id == *id)
                    .and_then(|r| r.title.clone())
                    .unwrap_or_default();
                self.edit.replace_text(title);
                self.editing = Some(id.clone());
            }
            Some(_) => {}
            None => self.editing = None,
        }
    }

    /// The edit of the field, for Rune to write the keystrokes into.
    pub fn edit_mut(&mut self) -> &mut TextEdit {
        &mut self.edit
    }

    /// The text of the field as typed now.
    pub fn typed(&self) -> &str {
        &self.edit.text
    }
}

/// What the page draws.
#[derive(Debug, Clone, Copy)]
pub struct Props<'a> {
    pub theme: Theme,
    /// `AppState::files`: the rows and everything around them.
    pub files: &'a FilesState,
    pub ui: &'a FilesUi,
    /// The zone the times are written in, minutes east of UTC.
    pub utc_offset_min: i32,
}
