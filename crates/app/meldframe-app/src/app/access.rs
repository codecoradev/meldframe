//! The access screens: sign-in, the Connected agents screen and the approvals (the rules are `meldframe-app-access`).

use crate::app::App;
use meldframe_app_model::{AccessOp, Effect};

impl App {
    pub(crate) fn access(&mut self, op: AccessOp) -> Vec<Effect> {
        meldframe_app_access::apply(&mut self.state.access, op, &mut self.events)
    }
}
