//! What the Import variables dialog keeps on top of the app layer: the text of its field, the note about the file it came from, and
//! whether the app layer holds something about that text that goes when the text changes.
//!
//! The result and the name of the file are the app layer's (`VariablesIo::import`, `import_source`); this is the view's own, and it
//! stays when the dialog closes (a close is not a Clear) until an import is applied or Clear is pressed, as the web copy's does.

use crate::import_words::{file_problem, file_read_note};
use meldframe_app_model::{Action, ImportStatus, VariablesIo};
use rune::{TextEdit, Tx};

/// What the person is told about the file they chose: read, or why not.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FileNote {
    pub ok: bool,
    pub text: String,
}

/// What the host found when it read the file the person chose (the file chooser and the reading are the host's: no trait for them
/// exists yet).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum FileRead {
    /// The text of the file, with its name and its size in bytes.
    Text {
        name: String,
        bytes: usize,
        text: String,
    },
    /// The file was not read: it is larger than the dialog reads (`bytes` is its size), or it could not be read as text.
    TooLarge {
        bytes: usize,
    },
    NotText,
    Unreadable,
}

/// The right to fill the field with the file a chooser will return: made by [`PanelUi::begin_choose`], handed back with the answer.
/// What the person does meanwhile (typing, Clear, an import that was applied, a close of the dialog, another press on Choose a file)
/// makes it stale, and the answer of a stale ticket changes nothing.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Ticket(u64);

/// The view state of the dialog.
#[derive(Debug)]
pub(crate) struct ImportUi {
    pub(crate) edit: TextEdit,
    note: Option<FileNote>,
    /// The size of the file the text came from, in bytes: the app layer holds its name.
    size: Option<usize>,
    /// Whether the app layer held a result or a file name at the last `sync`: what a change of the text has to put away.
    stale: bool,
    /// Whether the result of an applied import was already seen, so that the field is cleared once for each.
    applied_seen: bool,
    /// The number of the latest ticket made: a ticket of another number is stale.
    latest: u64,
    /// Whether the dialog was open at the last `sync`: a close is the end of a read that was under way.
    was_open: bool,
    /// The dialog opened since the last [`ImportUi::focus_field`]: the field is to take the focus.
    focus_pending: bool,
}

impl Default for ImportUi {
    fn default() -> Self {
        ImportUi {
            edit: TextEdit::new(""),
            note: None,
            size: None,
            stale: false,
            applied_seen: false,
            latest: 0,
            was_open: false,
            focus_pending: false,
        }
    }
}

impl ImportUi {
    /// Take what the app layer holds now. An import that was applied starts the field and the note again (a second press would only be
    /// refused as a duplicate, and the note would still say a file was read); a result that is gone lets the next one do the same.
    pub(crate) fn sync(&mut self, io: &VariablesIo) {
        if self.was_open && !io.import_open {
            self.stale_tickets();
        }
        self.focus_pending |= io.import_open && !self.was_open;
        self.focus_pending &= io.import_open;
        self.was_open = io.import_open;
        self.stale = io.import.is_some() || io.import_source.is_some();
        match io.import.as_ref().map(|r| r.status) {
            Some(ImportStatus::Imported) if !self.applied_seen => {
                self.applied_seen = true;
                self.clear_view();
            }
            None => self.applied_seen = false,
            Some(_) => {}
        }
    }

    /// The first stop of a dialog is its Close button in the header, where the web copy's dialog starts in the text field. A dialog that
    /// has just opened asks for the field to take the focus, once, however it was opened. A request made while the dialog is not drawn
    /// yet waits until it is, and is dropped when the person presses a key or a pointer button or the focus is asked for elsewhere.
    pub(crate) fn focus_field(&mut self, tx: &mut Tx) {
        if std::mem::take(&mut self.focus_pending) {
            tx.focus_when_shown("import-text", true);
        }
    }

    /// Every ticket made so far goes stale.
    fn stale_tickets(&mut self) {
        self.latest += 1;
    }

    fn clear_view(&mut self) {
        self.stale_tickets();
        self.edit.replace_text(String::new());
        self.note = None;
        self.size = None;
    }

    /// The person typed: the note about a file no longer describes the text. What the app layer holds about it goes too, once.
    pub(crate) fn typed(&mut self) -> Option<Action> {
        self.stale_tickets();
        self.note = None;
        self.size = None;
        std::mem::take(&mut self.stale).then_some(Action::ClearVariablesImport {})
    }

    /// Clear: the field and the note start again, and what the app layer holds about the text goes.
    pub(crate) fn clear(&mut self) -> Option<Action> {
        self.clear_view();
        std::mem::take(&mut self.stale).then_some(Action::ClearVariablesImport {})
    }

    pub(crate) fn text(&self) -> String {
        self.edit.text.clone()
    }

    /// The note under the field: why a file was not read, or that one was, with the name as the app layer made it safe.
    pub(crate) fn note(&self, source: Option<&str>) -> Option<FileNote> {
        self.note.clone().or_else(|| {
            let (bytes, name) = (self.size?, source?);
            Some(FileNote {
                ok: true,
                text: file_read_note(name, bytes),
            })
        })
    }

    /// Make a ticket for a choice of a file: every ticket made before it goes stale.
    #[must_use]
    pub(crate) fn begin_choose(&mut self) -> Ticket {
        self.stale_tickets();
        Ticket(self.latest)
    }

    /// The answer of a chooser. A stale ticket (see [`Ticket`]) changes nothing and tells the app layer nothing; a current one is used up
    /// by its answer, whether it carries a text or a reason. A file that was read fills the field, and one that was not leaves the field
    /// as it was, with the reason in the note. The actions are what the app layer is told, in order.
    pub(crate) fn file_read(&mut self, ticket: Ticket, read: FileRead) -> Vec<Action> {
        if ticket.0 != self.latest {
            return Vec::new();
        }
        self.stale_tickets();
        match read {
            FileRead::Text { name, bytes, text } => match file_problem(bytes) {
                Some(reason) => self.refused(reason),
                None => {
                    // The result of an earlier text is not about this one; only the name of a file that was read goes to the app layer.
                    let mut actions: Vec<Action> = std::mem::take(&mut self.stale)
                        .then_some(Action::ClearVariablesImport {})
                        .into_iter()
                        .collect();
                    self.edit.replace_text(text);
                    self.note = None;
                    self.size = Some(bytes);
                    actions.push(Action::ChooseVariablesImportSource { name });
                    actions
                }
            },
            FileRead::TooLarge { bytes } => {
                let reason = file_problem(bytes)
                    .unwrap_or_else(|| "This file could not be read.".to_owned());
                self.refused(reason)
            }
            FileRead::NotText => self.refused("This file could not be read as text.".to_owned()),
            FileRead::Unreadable => self.refused("This file could not be read.".to_owned()),
        }
    }

    fn refused(&mut self, reason: String) -> Vec<Action> {
        self.note = Some(FileNote {
            ok: false,
            text: reason,
        });
        Vec::new()
    }
}
