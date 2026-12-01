//! What the panel remembers, as plain data the host holds: which lanes the person folded or opened, what the last request was about, and
//! the line the status region says.
//!
//! The panel itself holds nothing, and a refusal's words depend on what the last request was about. The question being
//! asked (revert a batch, restore a checkpoint), the tab and whether a checkpoint was made are the app layer's (`AppState::confirm`,
//! `right_tab`, `Event::CheckpointMade`).

use crate::message::{About, Message, Tone, message_for};
use meldframe_app_model::{Action, ActivityOp, Event};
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
    about: About,
    /// The line of the status region: a refusal, a revert or a restore in words. The host clears it after a few seconds
    /// (`duration::NOTICE`); it holds no clock.
    pub message: Option<Message>,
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

    /// What the last request was about after `a` was sent: a checkpoint's request (Create, a confirmed revert or restore) or
    /// anything else. A review goes back to the words of a review; other actions leave it as it was. Asking to revert a batch also
    /// opens the lane of its actor for good (as if the person had opened it), so that a lane that is open only by default, because
    /// it was first, does not fold when another lane comes above it and take the Revert that the focus returns to out of the tree. No
    /// other action pins a lane, and a Restore has no lane.
    pub fn sent(&mut self, a: &Action) {
        if let Action::Activity {
            op: ActivityOp::AskRevert { batch },
        } = a
        {
            self.set_lane(&batch.actor, true);
        }
        self.about = match a {
            Action::CreateCheckpoint { .. }
            | Action::Activity {
                op: ActivityOp::ConfirmRevert { .. } | ActivityOp::ConfirmRestore { .. },
            } => About::Checkpoint,
            Action::SetBatchReview { .. } => About::Other,
            _ => self.about,
        };
    }

    /// What the events of one dispatch do to an open panel: a checkpoint this window asked for was made (the line says so), or the
    /// line says what a refusal, a revert or a restore was, or nothing. True when the line changed.
    pub fn saw(&mut self, events: &[Event]) -> bool {
        let next = if events
            .iter()
            .any(|e| matches!(e, Event::CheckpointMade { .. }))
        {
            Some(Message {
                tone: Tone::Info,
                text: "Checkpoint made.".to_owned(),
            })
        } else {
            message_for(events, self.about)
        };
        match next {
            Some(m) if self.message.as_ref() != Some(&m) => {
                self.message = Some(m);
                true
            }
            _ => false,
        }
    }
}
