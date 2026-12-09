//! What the screens remember, as plain data the host holds (the line the status region says), what a control asks the host for, and what
//! the screens draw.
//!
//! The screens hold nothing else: which screen is open, the rows, the cap being picked and the busy rows are the app layer's
//! (`AppState::access`). A refusal of a decision is an `Event::Refused` that the app layer raises once, so the host tells the view state
//! about each dispatch's events (`PanelUi::saw`) and the line stays until the next press or until the screen closes.

use crate::words::refusal_words;
use meldframe_app::{AccessOp, AccessState, Action, Event};
use meldframe_ui_rune::bound::Theme;

/// What a control of the screens asks the host for: a step of the access screens for the app layer.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Out {
    Op(AccessOp),
}

impl Out {
    /// The action the host dispatches for this press.
    pub fn action(self) -> Action {
        match self {
            Out::Op(op) => Action::Access { op },
        }
    }
}

/// The view state of the screens.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct PanelUi {
    /// The line of the status region: what the last refusal says, in words. The host clears it by [`PanelUi::sent`] and by
    /// [`PanelUi::closed`]; it holds no clock.
    pub message: Option<String>,
}

impl PanelUi {
    /// A press was sent: what the last refusal said was about the last press and not this one.
    pub fn sent(&mut self, _out: &Out) {
        self.message = None;
    }

    /// What the events of one dispatch say to an open screen: the last refusal in words. True when the line changed. A host calls it
    /// only while a screen is open (the line goes when the screens close: [`PanelUi::closed`]).
    pub fn saw(&mut self, events: &[Event]) -> bool {
        let Some(code) = events.iter().rev().find_map(|e| match e {
            Event::Refused { code } => Some(code),
            _ => None,
        }) else {
            return false;
        };
        let words = refusal_words(code).to_owned();
        let changed = self.message.as_deref() != Some(words.as_str());
        self.message = Some(words);
        changed
    }

    /// No screen is open: the line goes.
    pub fn closed(&mut self) {
        self.message = None;
    }
}

/// What the screens draw.
#[derive(Debug, Clone, Copy)]
pub struct Props<'a> {
    pub theme: Theme,
    /// `AppState::access`: the sign-in session, the two screens and their rows.
    pub access: &'a AccessState,
    pub ui: &'a PanelUi,
    /// The zone the times are written in, minutes east of UTC.
    pub utc_offset_min: i32,
}
