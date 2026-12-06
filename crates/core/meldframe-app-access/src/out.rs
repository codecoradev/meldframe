//! What one step of the access screens makes: effects for the shell and events for the front end, and the reads it may start.

use meldframe_app_model::{AccessRequest, AccessState, Effect, Event, SessionState};

/// The effects and the events of one step.
#[derive(Debug, Default)]
pub(crate) struct Out {
    pub(crate) fx: Vec<Effect>,
    pub(crate) events: Vec<Event>,
}

impl Out {
    /// Ask the shell for a request.
    pub(crate) fn ask(&mut self, request: AccessRequest) {
        self.fx.push(Effect::Access { request });
    }

    /// An action that could not be carried out: nothing changed.
    pub(crate) fn refuse(&mut self, code: &str) {
        self.events.push(Event::Refused {
            code: String::from(code),
        });
    }
}

/// Whether a person is signed in: the one gate of every step but the check of the session itself.
pub(crate) fn signed_in(s: &AccessState) -> bool {
    matches!(s.session, SessionState::SignedIn { .. })
}

/// Read the list of grants, unless a read is already out.
pub(crate) fn fetch_grants(s: &mut AccessState, out: &mut Out) {
    if !s.agents.loading {
        s.agents.loading = true;
        out.ask(AccessRequest::FetchGrants {});
    }
}

/// Read the approvals, unless a read is already out.
pub(crate) fn fetch_approvals(s: &mut AccessState, out: &mut Out) {
    if !s.approvals.loading {
        s.approvals.loading = true;
        out.ask(AccessRequest::FetchApprovals {});
    }
}

/// Read each screen that is open.
pub(crate) fn fetch_open(s: &mut AccessState, out: &mut Out) {
    if s.agents.open {
        fetch_grants(s, out);
    }
    if s.approvals.open {
        fetch_approvals(s, out);
    }
}

/// Nobody is signed in any more: what the screens held goes, and so do the screens and the timer.
pub(crate) fn signed_out(s: &mut AccessState) {
    s.session = SessionState::SignedOut {};
    s.agents = Default::default();
    s.approvals = Default::default();
    s.clock.poll_at_ms = None;
}
