//! What the Import variables dialog keeps on top of the app layer: the text of its field, and whether the app layer holds something
//! about that text that goes when the text changes.
//!
//! The result is the app layer's (`VariablesIo::import`); this is the view's own, and it stays when the dialog closes (a close is not a
//! Clear) until an import is applied or Clear is pressed, as the web copy's does.

use meldframe_app_model::{Action, ImportStatus, VariablesIo};
use rune::TextEdit;

/// The view state of the dialog.
#[derive(Debug)]
pub(crate) struct ImportUi {
    pub(crate) edit: TextEdit,
    /// Whether the app layer held a result or the name of a file at the last `sync`: what a change of the text has to put away.
    stale: bool,
}

impl Default for ImportUi {
    fn default() -> Self {
        ImportUi {
            edit: TextEdit::new(""),
            stale: false,
        }
    }
}

impl ImportUi {
    /// Take what the app layer holds now. An import that was applied starts the field again (a second press would only be refused as a
    /// duplicate).
    pub(crate) fn sync(&mut self, io: &VariablesIo) {
        self.stale = io.import.is_some() || io.import_source.is_some();
        if io
            .import
            .as_ref()
            .is_some_and(|r| r.status == ImportStatus::Imported)
        {
            self.clear_view();
        }
    }

    fn clear_view(&mut self) {
        self.edit.replace_text(String::new());
    }

    /// The person typed: what the app layer holds about the text it replaced goes, once.
    pub(crate) fn typed(&mut self) -> Option<Action> {
        std::mem::take(&mut self.stale).then_some(Action::ClearVariablesImport {})
    }

    /// Clear: the field starts again, and what the app layer holds about the text goes.
    pub(crate) fn clear(&mut self) -> Option<Action> {
        self.clear_view();
        std::mem::take(&mut self.stale).then_some(Action::ClearVariablesImport {})
    }

    pub(crate) fn text(&self) -> String {
        self.edit.text.clone()
    }
}
