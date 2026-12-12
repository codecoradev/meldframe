//! The access screens: sign-in, the Connected agents screen and the approvals (the rules are `meldframe-app-access`).
//!
//! The cargo feature `access` (on by default) links the rules. A build without it, which every Rune manifest asks for except the
//! crate that draws these screens (`access-ui-rune`, which turns it on for the whole Rune build), answers every access action with no
//! effect and no event: the state (`AppState::access`) stays what it was made as, `Unknown` and empty.

use crate::app::App;
use meldframe_app_model::{AccessOp, Effect, SessionState};

impl App {
    #[cfg(feature = "access")]
    pub(crate) fn access(&mut self, op: AccessOp) -> Vec<Effect> {
        meldframe_app_access::apply(&mut self.state.access, op, &mut self.events)
    }

    #[cfg(not(feature = "access"))]
    pub(crate) fn access(&mut self, _op: AccessOp) -> Vec<Effect> {
        Vec::new()
    }

    /// A connection was lost or an attempt failed: a person who is signed in is asked about again. A provider that ends a sign-in tells
    /// the server and no page, and a browser reports a socket refused for a dead cookie as a plain loss, so this is the one moment the
    /// app can learn of it; a `401` to the question is the app's own `signed_out`, which the shell turns into the way back to the
    /// sign-in. Nobody else is asked (no sign-in known, signed out, or a server with no sign-in routes), so a development server and a
    /// page with no person behind it send nothing.
    pub(crate) fn connection_lost(&mut self) -> Vec<Effect> {
        if matches!(self.state.access.session, SessionState::SignedIn { .. }) {
            self.access(AccessOp::CheckSession {})
        } else {
            Vec::new()
        }
    }
}
