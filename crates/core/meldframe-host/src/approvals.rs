//! The approval seam for a call with policy Ask (ADR-0010, E2.4).
//!
//! The gate refuses an Ask call as `forbidden`. A caller that wants an approval path submits through
//! [`Approvals::submit`] instead of `Gate::submit_with`: when the gate refuses the op because the policy is
//! Ask, a pending approval is opened and the caller gets `approval_required` with its id. The owner decides
//! ([`Approvals::decide`]); the same op sent again (same workspace, actor, file and whole op: key, command, `if_seq` and dependencies) is then admitted once.
//! The match does not include the facts the tier depends on (the size of the subtree), and `get` and `find`
//! can show a Pending or Approved approval as it was until the next `submit`, `decide` or `request` marks it
//! Expired.
//!
//! Nothing here authorises the decision: `decide` takes `by` as a label and records it. Who may approve is the
//! owner's call and arrives with E2.4 and Gatehouse. The clock is the caller's (`at`, the same unit as the
//! registry's); this crate reads no wall clock. Approvals live in memory: a restart forgets them, and a
//! pending one is then asked again, which is safe. The caller drops the finished ones
//! with [`Approvals::prune`] (an approval is dead after its ttl). An approval is consumed when the gate admits the op, not when the room applies it, so an
//! op the room then refuses has spent it; a consumed approval does not block a new one for the same op.
//!
//! Decisions have their own log ([`Approvals::decisions`]), not the activity log: an activity entry carries
//! the sequence number of an accepted op, the log requires those to rise, and its gaps mean lost writes. A
//! decision is not an op and has no sequence number.

mod answer;
mod gate;
mod ledger;
mod refusal;
mod state;

pub use answer::AnswerError;
pub use gate::ApprovalGate;
pub use ledger::{Approvals, Spent};
pub use refusal::{ApprovalRefusal, DecideError};
pub use state::{Approval, ApprovalState, Decision, Verdict};
