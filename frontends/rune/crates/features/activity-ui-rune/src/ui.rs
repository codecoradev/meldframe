//! What the panel remembers, as plain data the host holds (the panel itself holds nothing): which lanes the person folded or opened.
//! The question being asked (revert a batch, restore a checkpoint), the tab and whether a checkpoint was made are the app layer's
//! (`AppState::confirm`, `right_tab`, `Event::CheckpointMade`).

use meldframe_app_model::Action;
use std::collections::BTreeMap;

/// What a control of the panel asks the host for: an action for the app layer, or a change of the panel's own view state.
#[derive(Debug, Clone)]
#[allow(
    clippy::large_enum_variant,
    reason = "short-lived values, as `Action` itself; boxing would leak into every handler"
)]
pub enum Out {
    Action(Action),
    /// Open (`true`) or fold (`false`) the lane of `actor`.
    Lane {
        actor: String,
        open: bool,
    },
}

/// The view state of the panel.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct PanelUi {
    lanes: BTreeMap<String, bool>,
}

impl PanelUi {
    /// Open or folded: the person's choice for the actor if there is one, else only the first lane is open.
    pub fn lane_open(&self, actor: &str, index: usize) -> bool {
        self.lanes.get(actor).copied().unwrap_or(index == 0)
    }

    /// Open or fold a lane (the answer to [`Out::Lane`]).
    pub fn set_lane(&mut self, actor: &str, open: bool) {
        self.lanes.insert(actor.to_owned(), open);
    }
}
