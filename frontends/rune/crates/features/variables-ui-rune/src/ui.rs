//! What the panel remembers and how it reaches its host: the text each field shows while it is edited, the way the panel finds that
//! state in the host's, and what a control asks the host for.
//!
//! The panel itself holds nothing of the product. The text of a field lives in [`PanelUi`], the part of the view state the host keeps (the
//! shell's `TextEdit` of the kit's `Field`); the host calls [`PanelUi::sync`] with the app state after every change of the app layer, so
//! a value that changed elsewhere (another actor, an undo, a refused text) shows in the field.

use crate::import_state::{FileRead, ImportUi, Ticket};
use meldframe_app_model::{Action, AppState};
use meldframe_protocol::VarType;
use meldframe_ui_rune::drafts::{Draft, Drafts, HasDrafts};
use rune::{TextEdit, Tx};
use std::collections::BTreeMap;
use std::rc::Rc;

/// What a control of the panel asks the host for.
#[derive(Debug, Clone)]
#[allow(
    clippy::large_enum_variant,
    reason = "short-lived values, as `Action` itself; boxing would leak into every handler"
)]
pub enum Out {
    /// An action for the app layer.
    Action(Action),
    /// The person pressed Choose a file in the Import variables dialog: the host shows its file chooser, reads the file and hands what
    /// it found to [`PanelUi::file_read`] with the ticket, which goes stale if the person types, presses Clear or closes the dialog meanwhile. (No trait for a file to read exists in `meldframe-io-core` yet: that crate has only a save.)
    ChooseImportFile(Ticket),
}

/// Where the panel's [`PanelUi`] lives in the host's state `S`.
pub(crate) type Access<S> = Rc<dyn for<'a> Fn(&'a mut S) -> &'a mut PanelUi>;
/// How a request reaches the host.
pub(crate) type Send<S> = Rc<dyn Fn(&mut S, Out)>;

/// What the panel needs of the host: where its [`PanelUi`] is and how a request is sent. The host dispatches an action and then calls
/// [`PanelUi::sync`] (an action that the app layer refuses changes nothing, and the sync is what puts the field back).
pub struct Host<S> {
    pub(crate) ui: Access<S>,
    pub(crate) send: Send<S>,
    /// Whether the Export variables button can be pressed (see [`Host::without_export`]).
    pub(crate) export: bool,
}

impl<S: 'static> Host<S> {
    pub fn new(
        ui: impl for<'a> Fn(&'a mut S) -> &'a mut PanelUi + 'static,
        send: impl Fn(&mut S, Out) + 'static,
    ) -> Host<S> {
        Host {
            ui: Rc::new(ui),
            send: Rc::new(send),
            export: true,
        }
    }

    /// For a host that draws no Export variables dialog: the button is drawn disabled, so it is not a button that does nothing. The
    /// app layer holds an open Export variables dialog as a dialog (the plain keys and the palette are shut), so a host with no view
    /// for it must not be able to open it.
    #[must_use]
    pub fn without_export(mut self) -> Self {
        self.export = false;
        self
    }
}

meldframe_ui_rune::opaque_debug!(Host);

/// The panel's part of the view state: one text edit for each field, kept in step with the app state.
#[derive(Debug, Default)]
pub struct PanelUi {
    drafts: Drafts,
    /// The type the next variable of the manage view is made with.
    kind: Option<VarType>,
    /// For each collection, the mode the next mode of it copies the values of (none: the default one).
    copy_from: BTreeMap<String, String>,
    /// The text and the note of the Import variables dialog.
    pub(crate) import: ImportUi,
}

impl PanelUi {
    pub fn new() -> PanelUi {
        PanelUi::default()
    }

    /// Bring the fields in step with the app layer: a field takes the app layer's text when it changed, and a field that left the panel
    /// is dropped. The fields are the search and the value of each listed variable in the mode its collection is on.
    pub fn sync(&mut self, state: &AppState) {
        self.apply(crate::fields::fields(state));
        self.import.sync(&state.variables_io);
    }

    /// Put the focus in the text field of the Import variables dialog when it has just opened, as the web copy's dialog does (Rune's
    /// own first stop is the Close button of the header). A host calls it from the hook that runs after every handler and before the
    /// view commits (Rune's `poll`), with the change's `Tx`; it asks once for each opening and does nothing at any other time.
    pub fn focus_import_field(&mut self, tx: &mut Tx) {
        self.import.focus_field(tx);
    }

    /// What the host read of the file the person chose in the Import variables dialog (`Out::ChooseImportFile`): the field takes the text
    /// of a file that was read, and the note says why one was not. The actions are for the app layer, in order.
    ///
    /// The ticket goes stale when the person types, presses Clear, applies an import or makes a newer ticket, and an answer of a stale
    /// ticket changes nothing and returns no action. A close of the dialog is seen at [`Self::sync`] (the open flag going from true to
    /// false), so a host must call `sync` after every change of the app layer: a close and a reopen batched into one `sync` would not be
    /// seen, and a read begun before the close would still be accepted. That is unproven until a real host exists.
    pub fn file_read(&mut self, ticket: Ticket, read: FileRead) -> Vec<Action> {
        self.import.file_read(ticket, read)
    }

    /// Start a choice of a file: the ticket goes back with the answer to [`Self::file_read`]. The dialog's Choose a file button makes one
    /// and hands it to the host in `Out::ChooseImportFile`; a host that starts a read some other way makes its own. Making a ticket
    /// puts every earlier one away.
    #[must_use]
    pub fn begin_choose(&mut self) -> Ticket {
        self.import.begin_choose()
    }

    /// Take `fields` (the key and the text the app layer shows for each) as the fields of the panel.
    pub(crate) fn apply(&mut self, fields: Vec<(String, String)>) {
        self.drafts
            .retain(|k, _| fields.iter().any(|(f, _)| f == k));
        for (key, value) in fields {
            match self.drafts.get_mut(&key) {
                None => {
                    let edit = TextEdit::new(value.as_str());
                    self.drafts.insert(key, Draft { edit, shown: value });
                }
                Some(d) if d.shown != value => {
                    d.edit.replace_text(value.clone());
                    d.shown = value;
                }
                Some(_) => {}
            }
        }
    }

    /// The type the next variable is made with: colour until another is chosen.
    pub(crate) fn new_kind(&self) -> VarType {
        self.kind.unwrap_or(VarType::Color)
    }

    pub(crate) fn set_new_kind(&mut self, kind: VarType) {
        self.kind = Some(kind);
    }

    /// The mode the next mode of `collection` copies the values of, if one was chosen.
    pub(crate) fn copy_from(&self, collection: &str) -> Option<String> {
        self.copy_from.get(collection).cloned()
    }

    pub(crate) fn set_copy_from(&mut self, collection: &str, mode: &str) {
        self.copy_from
            .insert(collection.to_owned(), mode.to_owned());
    }
}

impl HasDrafts for PanelUi {
    fn drafts(&self) -> &Drafts {
        &self.drafts
    }

    fn drafts_mut(&mut self) -> &mut Drafts {
        &mut self.drafts
    }
}
