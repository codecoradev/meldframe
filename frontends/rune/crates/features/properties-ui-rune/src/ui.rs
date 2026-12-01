//! The view state of the panel that is not the app layer's: the text each field shows while it is edited, and the way the panel
//! reaches it and the action sender in the host's state.

use crate::ctx::Ctx;
use meldframe_app_model::{Action, Properties};
use meldframe_ui_rune::bound::{Theme, shared_kit};
use rune::TextEdit;
use std::collections::BTreeMap;
use std::fmt;
use std::rc::Rc;

/// Where the panel's [`PanelUi`] lives in the host's state `S`.
pub(crate) type Access<S> = Rc<dyn for<'a> Fn(&'a mut S) -> &'a mut PanelUi>;
/// How an action reaches the app layer.
pub(crate) type Send<S> = Rc<dyn Fn(&mut S, Action)>;

/// What the panel needs of the host: where its [`PanelUi`] is and how to send an action. The host dispatches the action and then
/// calls [`PanelUi::sync`] (an action that the app layer refuses changes nothing, and the sync is what puts the field back).
pub struct Host<S> {
    pub(crate) ui: Access<S>,
    pub(crate) send: Send<S>,
}

impl<S: 'static> Host<S> {
    pub fn new(
        ui: impl for<'a> Fn(&'a mut S) -> &'a mut PanelUi + 'static,
        send: impl Fn(&mut S, Action) + 'static,
    ) -> Host<S> {
        Host {
            ui: Rc::new(ui),
            send: Rc::new(send),
        }
    }
}

impl<S> fmt::Debug for Host<S> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Host").finish_non_exhaustive()
    }
}

/// The text of one field: what the person is editing, and the text the app layer showed last (so that a change of the app layer's
/// text is told from a keystroke).
#[derive(Debug)]
struct Draft {
    edit: TextEdit,
    shown: String,
}

/// The panel's part of the view state: one text edit for each field of the selected node, kept in step with `AppState::properties`.
#[derive(Debug, Default)]
pub struct PanelUi {
    node: Option<String>,
    drafts: BTreeMap<String, Draft>,
    weight_open: bool,
}

impl PanelUi {
    pub fn new() -> PanelUi {
        PanelUi::default()
    }

    /// Bring every field in step with the app layer: a field takes the app layer's text when it changed (another actor, an undo),
    /// the drafts of another node are forgotten, and a field that left the panel is dropped. The fields are the view's own: the
    /// same sections run once with nothing drawn.
    pub fn sync(&mut self, p: Option<&Properties>) {
        let Some(p) = p else {
            *self = PanelUi::default();
            return;
        };
        if self.node.as_deref() != Some(p.id.as_str()) {
            self.drafts.clear();
            self.weight_open = false;
            self.node = Some(p.id.clone());
        }
        let kit = shared_kit(Theme::Dark);
        let fields = Ctx::<()>::collecting(&kit, p).fields();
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

    /// Whether the menu of the font weight is open (view state: the app layer has no part in it).
    pub(crate) fn weight_open(&self) -> bool {
        self.weight_open
    }

    pub(crate) fn toggle_weight(&mut self) {
        self.weight_open = !self.weight_open;
    }

    pub(crate) fn close_weight(&mut self) {
        self.weight_open = false;
    }

    /// The edit of a field, for the view to show.
    pub(crate) fn edit(&self, key: &str) -> Option<&TextEdit> {
        self.drafts.get(key).map(|d| &d.edit)
    }

    /// The edit of a field, for Rune to write the keystrokes into.
    pub(crate) fn edit_mut(&mut self, key: &str) -> &mut TextEdit {
        &mut self
            .drafts
            .entry(key.to_owned())
            .or_insert_with(|| Draft {
                edit: TextEdit::new(""),
                shown: String::new(),
            })
            .edit
    }

    /// The text of a field as typed now.
    pub(crate) fn typed(&self, key: &str) -> String {
        self.edit(key).map(|e| e.text.clone()).unwrap_or_default()
    }

    /// Put back the text the app layer showed last: what a commit does once it is sent, so a refused text does not stay (an accepted
    /// one is replaced by the app layer's own form of it at the sync).
    pub(crate) fn revert(&mut self, key: &str) {
        if let Some(d) = self.drafts.get_mut(key) {
            d.edit.replace_text(d.shown.clone());
        }
    }
}
