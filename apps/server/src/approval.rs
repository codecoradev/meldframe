//! The approval path of the server (E2.4, ADR-0010): a call that the gate says Ask for opens an approval, the owner
//! decides, and the same call sent again is admitted once.
//!
//! The state machine is `meldframe_host::approvals`; this is how the server uses it: when a call may ask, who may
//! answer, and what goes to the call log.

use crate::clock::now;
use crate::{Server, SharedServer};
use meldframe_host::Gate;
use meldframe_host::approvals::{AnswerError, Approval, ApprovalGate, ApprovalState};
use meldframe_host::calls::CallEntry;
use meldframe_http_approvals::Approver;
use meldframe_principal::PersonRef;

/// How long an approval lives, pending or approved (15 minutes: a working default, the owner's to change).
pub const APPROVAL_TTL_MS: u64 = 15 * 60 * 1000;

/// Change the gate under an approval gate without losing the flag that lets an approved op through.
pub(crate) fn tune(gate: &mut ApprovalGate, f: impl FnOnce(Gate) -> Gate) {
    let inner = std::mem::take(&mut **gate);
    **gate = f(inner);
}

impl Server {
    /// Set how long an approval lives (default [`APPROVAL_TTL_MS`]). Approvals made before are forgotten.
    pub fn with_approval_ttl(mut self, ms: u64) -> Self {
        self.approvals = meldframe_host::approvals::Approvals::new(ms);
        self
    }

    /// The approvals of `workspace` that wait for an answer, oldest first. One whose time has passed is left out even
    /// when the state machine has not marked it yet (that happens at the next call that reads the clock), because a
    /// person must not be offered an answer that would be refused.
    pub fn pending_approvals(&self, workspace: &str) -> Vec<Approval> {
        let at = now();
        (self.approvals.pending(workspace).into_iter())
            .filter(|a| a.expires_at > at)
            .cloned()
            .collect()
    }

    /// The person's answer to an approval of their workspace: `approved` lets the same call through once, else it stays
    /// refused (rules of `Approvals::answer`). Only a person answers, and the type says so: a [`PersonRef`] is what
    /// `Principal::as_person` builds for a person and for no other principal, so an agent has none to pass and a plain
    /// `Principal` does not compile here. The routes of `meldframe-http-approvals` are the one caller; no MCP tool offers
    /// this, because an agent would try it. One call-log entry, with the person's actor.
    pub fn decide_approval(
        &mut self,
        who: PersonRef<'_>,
        id: &str,
        approved: bool,
    ) -> Result<ApprovalState, AnswerError> {
        let at = now();
        let a = self.approvals.answer(who, id, approved, at)?;
        let (state, file) = (a.state, a.file.clone());
        let entry = CallEntry::approval_decision(at, who.principal(), &file, approved);
        self.calls.record(entry);
        Ok(state)
    }

    /// Deny every open approval of `actor` in `workspace` and say how many (`Approvals::deny_open_of`): what the end of
    /// a grant does to the approvals of its agent, whose actor is `agent:<grant id>`. Nobody answers, so the call log has
    /// no entry; the decision log of the state machine has one for each, with no one named.
    pub fn deny_open_approvals_of(&mut self, workspace: &str, actor: &str) -> usize {
        self.approvals.deny_open_of(workspace, actor, now())
    }
}

/// The server behind the routes of `meldframe-http-approvals` (ADR-0022, slice 17): the same calls as above, each under the
/// lock of the shared server.
impl Approver for SharedServer {
    fn pending(&self, who: PersonRef<'_>) -> Vec<Approval> {
        self.pending_approvals(who.workspace())
    }

    fn decide(
        &self,
        who: PersonRef<'_>,
        id: &str,
        approved: bool,
    ) -> Result<ApprovalState, AnswerError> {
        self.decide_approval(who, id, approved)
    }

    fn deny_open_of(&self, workspace: &str, actor: &str) -> usize {
        self.deny_open_approvals_of(workspace, actor)
    }
}
