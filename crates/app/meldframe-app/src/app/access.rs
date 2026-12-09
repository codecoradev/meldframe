//! The access screens: sign-in, the Connected agents screen and the approvals (the rules are `meldframe-app-access`).
//!
//! The cargo feature `access` (on by default) links the rules. A build without it, which every Rune manifest asks for except the
//! crate that draws these screens (`access-ui-rune`, which turns it on for the whole Rune build), answers every access action with no
//! effect and no event: the state (`AppState::access`) stays what it was made as, `Unknown` and empty.

use crate::app::App;
use meldframe_app_model::{AccessOp, Effect};

impl App {
    #[cfg(feature = "access")]
    pub(crate) fn access(&mut self, op: AccessOp) -> Vec<Effect> {
        meldframe_app_access::apply(&mut self.state.access, op, &mut self.events)
    }

    #[cfg(not(feature = "access"))]
    pub(crate) fn access(&mut self, _op: AccessOp) -> Vec<Effect> {
        Vec::new()
    }
}
