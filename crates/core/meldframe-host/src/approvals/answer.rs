//! The owner's answer with the rules of a workspace: see [`Approvals::answer`].

use super::{Approval, ApprovalState, Approvals, DecideError, Verdict};
use meldframe_principal::PersonRef;
use std::fmt;

/// Why [`Approvals::answer`] did nothing.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum AnswerError {
    /// An actor cannot answer its own request: the owner is somebody else.
    OwnRequest { id: String },
    /// Unknown (to this workspace), already decided, or expired.
    Decide(DecideError),
}

impl fmt::Display for AnswerError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            AnswerError::OwnRequest { id } => {
                write!(
                    f,
                    "approval {id} is a request of this actor: its own answer does not count"
                )
            }
            AnswerError::Decide(e) => write!(f, "{e}"),
        }
    }
}

impl std::error::Error for AnswerError {}

impl Approvals {
    /// `decide` for a person: the approval must be of the person's workspace (another workspace's is `Unknown`) and
    /// not the person's own request (`OwnRequest`). `who.actor()` is recorded as the one who decided. The parameter is a
    /// [`PersonRef`], which `Principal::as_person` makes for a principal whose credential is a person's and for no other,
    /// so an agent cannot answer, its own request or another's, and a plain `Principal` does not compile here
    /// (`tests/ui`).
    pub fn answer(
        &mut self,
        who: PersonRef<'_>,
        id: &str,
        approved: bool,
        at: u64,
    ) -> Result<&Approval, AnswerError> {
        match self.get(id) {
            Some(a) if a.workspace == who.workspace() && a.actor == who.actor() => {
                return Err(AnswerError::OwnRequest { id: id.into() });
            }
            Some(a) if a.workspace == who.workspace() => {}
            _ => return Err(AnswerError::Decide(DecideError::Unknown { id: id.into() })),
        }
        let verdict = if approved {
            Verdict::Approve
        } else {
            Verdict::Deny
        };
        self.decide(id, verdict, who.actor(), at)
            .map_err(AnswerError::Decide)
    }

    /// Deny every open approval (pending or approved, not yet used) of `actor` in `workspace`, and say how many: the
    /// server's own answer when the grant behind an agent's actor ends (ADR-0022, slice 17), so a delete that a person
    /// approved a minute ago cannot be admitted by an agent whose access was just taken away. The decision log has the
    /// entry with no `by`, as for an expiry. An approval of another workspace or another actor is not touched.
    pub fn deny_open_of(&mut self, workspace: &str, actor: &str, at: u64) -> usize {
        self.deny_open_where(at, |a| a.workspace == workspace && a.actor == actor)
    }

    /// Deny every open approval (pending or approved, not yet used) of any actor for `file` in `workspace`, and say how
    /// many: the server's own answer when the file is deleted (ADR-0029), so an approval of an op on a file that is gone
    /// cannot be spent on a file that is made again under the same name, and no row of the file stays in the pending list.
    /// The decision log has the entries with no `by`. Other files and other workspaces are not touched.
    pub fn deny_open_in_file(&mut self, workspace: &str, file: &str, at: u64) -> usize {
        self.deny_open_where(at, |a| a.workspace == workspace && a.file == file)
    }

    fn deny_open_where(&mut self, at: u64, hit: impl Fn(&Approval) -> bool) -> usize {
        self.expire_due(at);
        let mut n = 0;
        for i in 0..self.items.len() {
            let a = &mut self.items[i];
            let open = matches!(a.state, ApprovalState::Pending | ApprovalState::Approved);
            if open && hit(a) {
                a.state = ApprovalState::Denied;
                self.record(i, ApprovalState::Denied, None, at);
                n += 1;
            }
        }
        n
    }
}
