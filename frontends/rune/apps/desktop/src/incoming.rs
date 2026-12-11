//! What the page's own events hand the shell: an image that was uploaded for a shape, the words of a file that was refused, and the late
//! answer of a copy to the clipboard.
//!
//! The app layer decides the fill (`Action::SetImageFill`: one undo step, the id checked, a node that is gone refused); the shell
//! passes it on and keeps the words of a refusal for the status line until the next file is taken.

use crate::State;
use meldframe_app::Action;
use meldframe_io_core::IoError;

/// A fact the page's events (a paste, a drop and the upload behind them) brought to the shell.
#[derive(Debug, Clone)]
pub enum Incoming {
    /// The upload made the asset `asset_id`: it fills `node`, the shape that was selected when the file was pasted or dropped.
    Fill { node: String, asset_id: String },
    /// A file was refused; these are the words to show.
    Notice(String),
    /// The platform answered a copy it had said was pending (`meldframe_io_core::Copied::Pending(ticket)`): the Export dialog's line
    /// says how it ended. An answer for a copy that is no longer the dialog's line changes nothing.
    Copied {
        ticket: u64,
        result: Result<(), IoError>,
    },
    /// An action the page's own network calls brought: the answer of a request of the file list, which belongs to no open file and so
    /// has no link to come back through (`State::carry_files`).
    Act(Box<Action>),
}

/// The most characters of the words kept for the status line.
const MAX_WORDS: usize = 200;

impl State {
    /// Take what the page brought. True when something the view shows changed: the app raised an event, or the words did.
    pub fn receive(&mut self, incoming: Incoming) -> bool {
        match incoming {
            Incoming::Fill { node, asset_id } => {
                let cleared = self.intake.take().is_some();
                let changed = self.apply(Action::SetImageFill {
                    id: node,
                    asset_id,
                    fit: None,
                });
                changed || cleared
            }
            Incoming::Notice(words) => {
                // The words are the shell's own, but a text that enters the state is made safe where it enters (U9).
                let words = meldframe_text::label(&words, MAX_WORDS);
                let changed = self.intake.as_deref() != Some(words.as_str());
                self.intake = Some(words);
                changed
            }
            Incoming::Copied { ticket, result } => self.panels.export.settle_copy(ticket, result),
            Incoming::Act(action) => self.apply(*action),
        }
    }
}
