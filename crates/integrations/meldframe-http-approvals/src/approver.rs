//! The seam between the routes and whatever keeps the approvals: see [`Approver`].

use meldframe_host::approvals::{AnswerError, Approval, ApprovalState};
use meldframe_principal::PersonRef;

/// What the routes ask of the server. Every method is synchronous and may block (the server's lock, the store), so the
/// routes call it on the blocking pool, under the call's slot and time limit.
///
/// Both calls that a person makes take a [`PersonRef`], which `Principal::as_person` builds for a person and for no
/// other principal: the signature is the check, and a plain `Principal` does not compile there (`tests/compile_fail.rs`).
/// The workspace is the person's own and comes from the credential, never from the request.
pub trait Approver: Send + Sync + 'static {
    /// The approvals of the person's workspace that wait for an answer, oldest first. One that is past its time is not
    /// listed, whether or not the state machine has marked it yet.
    fn pending(&self, who: PersonRef<'_>) -> Vec<Approval>;

    /// The person's answer to the approval `id`: `approved` lets the agent's same call through once, else it stays
    /// refused. An approval of another workspace is `Unknown`, the person's own request is refused, and a second answer
    /// is `NotPending` (rules of `Approvals::answer`).
    fn decide(
        &self,
        who: PersonRef<'_>,
        id: &str,
        approved: bool,
    ) -> Result<ApprovalState, AnswerError>;

    /// Deny every open approval of `actor` in `workspace`, and say how many. Not a route: the server's own answer, for
    /// the hook of the grants routes that is called when a grant ends (`Grants::on_ended`), so that an approval of an
    /// agent whose access was taken away cannot be answered or used afterwards. It takes no person because nobody is
    /// answering: the denial is logged with no one named.
    fn deny_open_of(&self, workspace: &str, actor: &str) -> usize;
}
