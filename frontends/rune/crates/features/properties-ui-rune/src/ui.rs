//! The view state of the panel that is not the app layer's: the text each field shows while it is edited, and the way the panel
//! reaches it and the action sender in the host's state.

use meldframe_app_model::Action;
use meldframe_ui_rune::drafts::{Draft, Drafts, HasDrafts};
use rune::TextEdit;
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

meldframe_ui_rune::opaque_debug!(Host);

/// The panel's part of the view state: one text edit for each field of the selected node, kept in step with `AppState::properties`.
#[derive(Debug, Default)]
pub struct PanelUi {
    node: Option<String>,
    drafts: Drafts,
    weight_open: bool,
    tile_cursor: usize,
}

impl PanelUi {
    pub fn new() -> PanelUi {
        PanelUi::default()
    }

    /// Bring the fields in step with what the sections made for node `node` (`fields`: the key and the text of each): a field takes
    /// the app layer's text when it changed, the drafts of another node are forgotten, and a field that left the panel is dropped.
    pub(crate) fn apply(&mut self, node: &str, fields: Vec<(String, String)>) {
        if self.node.as_deref() != Some(node) {
            self.drafts.clear();
            self.weight_open = false;
            self.tile_cursor = 0;
            self.node = Some(node.to_owned());
        }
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

    /// Forget everything: no node is selected.
    pub(crate) fn clear(&mut self) {
        *self = PanelUi::default();
    }

    /// Whether the menu of the font weight is open (view state: the app layer has no part in it).
    pub(crate) fn weight_open(&self) -> bool {
        self.weight_open
    }

    /// The tile of the image picker that is the Tab stop (view state: the app layer has no part in it).
    pub(crate) fn tile_cursor(&self) -> usize {
        self.tile_cursor
    }

    pub(crate) fn set_tile_cursor(&mut self, i: usize) {
        self.tile_cursor = i;
    }

    pub(crate) fn toggle_weight(&mut self) {
        self.weight_open = !self.weight_open;
    }

    pub(crate) fn close_weight(&mut self) {
        self.weight_open = false;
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
