//! What one step of the file list page makes: effects for the shell and events for the front end.

use meldframe_app_model::{Effect, Event, FilesRequest, FilesState};

/// The effects and the events of one step.
#[derive(Debug, Default)]
pub(crate) struct Out {
    pub(crate) fx: Vec<Effect>,
    pub(crate) events: Vec<Event>,
}

impl Out {
    /// Ask the shell for a request.
    pub(crate) fn ask(&mut self, request: FilesRequest) {
        self.fx.push(Effect::Files { request });
    }

    /// An action that could not be carried out: nothing changed (the page may say why).
    pub(crate) fn refuse(&mut self, code: &str) {
        self.events.push(Event::Refused {
            code: String::from(code),
        });
    }
}

/// Read the first page, unless a read is already out.
pub(crate) fn fetch_first(s: &mut FilesState, out: &mut Out) {
    if !s.loading {
        s.loading = true;
        s.loading_more = false;
        out.ask(FilesRequest::FetchPage { after: None });
    }
}

/// The server does not know this person: nothing of the list stays, and the page says so.
pub(crate) fn signed_out(s: &mut FilesState) {
    s.rows.clear();
    s.loaded = false;
    s.loading = false;
    s.loading_more = false;
    s.creating = false;
    s.more = false;
    s.cursor = None;
    s.renaming = None;
    s.asking = None;
    s.refusal = None;
    s.error = Some("unauthenticated".into());
}
