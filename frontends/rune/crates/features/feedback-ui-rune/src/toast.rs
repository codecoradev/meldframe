//! The clock of the toast: one message at a time, shown for a while, replaced by the next. View state the host holds, as the web's
//! `Toaster` holds it in the page; it keeps no document state and reads no clock, because the time is a payload (`now_ms`), as it is for
//! the app layer.

use crate::banner::Tone;
use crate::notice::notice_from_events;
use meldframe_app_model::Event;
use meldframe_ui_rune::bound::{duration, duration_of};

/// What the toast draws. `id` changes with every `show`, so the same words said twice are a new message.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Toast {
    pub id: u64,
    pub text: String,
    pub tone: Tone,
}

/// The toast of a window: the message that is up, and when it came.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ToastUi {
    shown: Option<(Toast, u64)>,
    count: u64,
}

impl ToastUi {
    /// The message that is up, or none.
    pub fn current(&self) -> Option<&Toast> {
        self.shown.as_ref().map(|(t, _)| t)
    }

    /// Say `text`; it takes the place of the message that was up and stays for the `notice` duration of the tokens.
    pub fn show(&mut self, text: impl Into<String>, tone: Tone, now_ms: u64) {
        self.count += 1;
        let toast = Toast {
            id: self.count,
            text: text.into(),
            tone,
        };
        self.shown = Some((toast, now_ms));
    }

    /// Take the message away now (the Dismiss button). True when there was one.
    pub fn dismiss(&mut self) -> bool {
        self.shown.take().is_some()
    }

    /// When the message that is up goes by itself, on the clock of the `now_ms` it was given, or none when nothing is up. The shell draws
    /// again only on an event, so a host that wants the message gone on time asks for a wake at this moment and then calls `tick`.
    pub fn expires_at(&self) -> Option<u64> {
        self.shown
            .as_ref()
            .map(|(_, since)| since.saturating_add(up()))
    }

    /// Take the message away when its time is up. True when it went. A clock that steps back (`now_ms` before the time the message came)
    /// does not keep it up longer: the message counts as shown at the time the clock now says.
    pub fn tick(&mut self, now_ms: u64) -> bool {
        match &mut self.shown {
            Some((_, since)) => {
                *since = (*since).min(now_ms);
                if now_ms - *since >= up() {
                    return self.dismiss();
                }
                false
            }
            None => false,
        }
    }

    /// What the events of one dispatch do to the toast: the last refusal among them is said, as a warning. `covered` is true when the
    /// open Activity panel words that refusal itself (`activity_ui_rune::message_for` gave a warning for the same events), which is
    /// then not said twice; only the host knows, because this crate imports no other feature crate. True when the toast changed.
    pub fn saw(&mut self, events: &[Event], covered: bool, now_ms: u64) -> bool {
        match notice_from_events(events) {
            Some(text) if !covered => {
                self.show(text, Tone::Warning, now_ms);
                true
            }
            _ => false,
        }
    }
}

/// How long a message stays: the `notice` duration of the tokens, in milliseconds.
fn up() -> u64 {
    duration_of(duration::NOTICE).as_millis() as u64
}
