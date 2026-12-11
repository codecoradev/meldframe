//! The approvals of a process and the log of their decisions.

use super::gate::Lift;
use super::{
    Approval, ApprovalGate, ApprovalRefusal, ApprovalState, DecideError, Decision, Verdict,
};
use crate::rooms::{ActivityEntry, ActivityKind};
use crate::{Gate, NodeFacts, Op, Principal, Refusal, Report};
use meldframe_module::{Policy, RiskTier};
use std::collections::hash_map::RandomState;
use std::hash::{BuildHasher, Hasher};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};

/// The approval a call spent, if it spent one (see [`Approvals::begin_file_delete`]).
#[derive(Debug)]
#[must_use = "a call that fails after spending an approval gives it back with Approvals::unspend"]
pub struct Spent(Option<String>);

/// The approvals of a process, and the log of their decisions.
#[derive(Debug)]
pub struct Approvals {
    pub(super) ttl: u64,
    /// Approvals opened so far: the input of the next id, so a pruned id is never issued again.
    pub(super) issued: u64,
    /// The keys of this run: an id is a keyed hash of `issued`, so it is not a count and not guessable.
    pub(super) keys: RandomState,
    pub(super) items: Vec<Approval>,
    pub(super) log: Vec<Decision>,
}

impl Approvals {
    /// How many decisions [`Approvals::prune`] keeps in the log.
    pub const MAX_DECISIONS: usize = 1_000;
    /// Open (pending or approved) approvals one actor may hold; a call that would open one more is refused.
    pub const MAX_OPEN_PER_ACTOR: usize = 20;
    /// Open approvals one workspace may hold.
    pub const MAX_OPEN_PER_WORKSPACE: usize = 100;
    /// Approvals kept in all, finished ones included, so every scan of them is short. Finished ones go with
    /// [`Approvals::prune`].
    pub const MAX_ITEMS: usize = 2_000;
    /// The longest idempotency key (in characters) an approval is opened for; MCP caps keys at the same length.
    pub const MAX_KEY_CHARS: usize = 100;

    /// Approvals that live `ttl` clock units from the request.
    pub fn new(ttl: u64) -> Self {
        Approvals {
            ttl,
            issued: 0,
            keys: RandomState::new(),
            items: Vec::new(),
            log: Vec::new(),
        }
    }

    /// A gate with the policy `base` (chain `.quota(n)` for a quota) that can admit an approved op: while
    /// [`Approvals::submit`] admits one through it, and only then, an Ask from `base` reads as Auto. The flag
    /// belongs to this one gate, and `submit` holds `&mut` on it, so no other gate and no other call sees it
    /// lifted. Deny and the quota stay as `base` and the gate say, and the approved op is counted in the gate
    /// like any other. `submit` takes only this kind of gate.
    pub fn gate(
        &self,
        base: impl Fn(&Principal, RiskTier) -> Policy + Send + Sync + 'static,
    ) -> ApprovalGate {
        let once = Arc::new(AtomicBool::new(false));
        let lifted = Arc::clone(&once);
        let gate = Gate::with_policy(move |who, tier| match base(who, tier) {
            Policy::Ask if lifted.load(Ordering::SeqCst) => Policy::Auto,
            policy => policy,
        });
        ApprovalGate { gate, once }
    }

    /// Admit `op` as `gate` does, and when the only obstacle is the Ask policy, work through the approval.
    /// One op per call (an approval covers one op). A gate that admits the op needs no approval; any other
    /// refusal (Deny, quota, shape) stays as it is, and an approval never lifts it: the approved op is
    /// admitted only after the gate itself has said Ask. An approved op goes through the same gate again with
    /// its Ask read as Auto (see [`Approvals::gate`]), so the facts, the tier and the quota are the real
    /// ones, and the approval is consumed there, at admission: an op the room then refuses has spent it.
    pub fn submit(
        &mut self,
        gate: &mut ApprovalGate,
        who: &Principal,
        file: &str,
        op: Op,
        facts: &dyn NodeFacts,
        at: u64,
    ) -> Result<Report, ApprovalRefusal> {
        self.expire_due(at);
        match gate.submit_with(who, vec![op.clone()], facts) {
            Ok(report) => {
                // Admitted without the approval (the policy or the tier changed): an approval for this
                // op is spent with it, so it cannot admit the op again later.
                if let Some(i) = self.matching(who, file, &op, Some(ApprovalState::Approved)) {
                    self.items[i].state = ApprovalState::Consumed;
                }
                return Ok(report);
            }
            Err(Refusal::Forbidden {
                policy: Policy::Ask,
                ..
            }) => {}
            Err(other) => return Err(ApprovalRefusal::Refused(other)),
        }
        let i = self.slot(who, file, &op, at)?;
        let id = self.items[i].id.clone();
        match self.items[i].state {
            // `slot` never returns a consumed approval; were it to, asking again is the safe answer.
            ApprovalState::Pending | ApprovalState::Consumed => {
                Err(ApprovalRefusal::Required { id })
            }
            ApprovalState::Denied => Err(ApprovalRefusal::Denied { id }),
            ApprovalState::Expired => Err(ApprovalRefusal::Expired { id }),
            ApprovalState::Approved => {
                let admitted = {
                    let flag = Arc::clone(&gate.once);
                    let _lift = Lift::new(&flag);
                    gate.submit_with(who, vec![op], facts)
                };
                let report = admitted.map_err(ApprovalRefusal::Refused)?;
                self.items[i].state = ApprovalState::Consumed;
                Ok(report)
            }
        }
    }

    /// The key every approval of a file delete carries: a delete of a file has no idempotency key of its own, and an
    /// approval of it is one actor's, for one file, once.
    pub const FILE_DELETE_KEY: &'static str = "delete_file";

    /// Judge an agent's delete of a whole file (ADR-0029), as [`Approvals::submit`] judges the delete of a frame:
    /// `policy` is what `Principal::policy` says for the Delete tier and the registry's policy of `delete_file`.
    /// `Auto` needs no approval (a person's delete, or a registry that relaxes it) and spends one that covers the
    /// file, so it cannot admit a later delete; `Deny` is `forbidden` and opens nothing; `Ask` opens a pending
    /// approval (or finds the one that covers it) and says `Required`, `Denied` or `Expired`, and an approved one is
    /// consumed here and lets the delete through, once. The approval's kind is `remove_file` and its node the file.
    pub fn submit_file_delete(
        &mut self,
        who: &Principal,
        file: &str,
        policy: Policy,
        at: u64,
    ) -> Result<(), ApprovalRefusal> {
        self.begin_file_delete(who, file, policy, at).map(|_| ())
    }

    /// [`Approvals::submit_file_delete`] that says which approval it spent, so a caller whose delete then fails in the
    /// store can give it back with [`Approvals::unspend`]: a database that is down must not burn the person's answer.
    pub fn begin_file_delete(
        &mut self,
        who: &Principal,
        file: &str,
        policy: Policy,
        at: u64,
    ) -> Result<Spent, ApprovalRefusal> {
        self.expire_due(at);
        let (key, command) = (Self::FILE_DELETE_KEY, format!("remove_file:{file}"));
        let covering = |s: &Self, state| s.matching_raw(who, file, key, &command, state);
        match policy {
            Policy::Auto => {
                let mut spent = Spent(None);
                if let Some(i) = covering(self, Some(ApprovalState::Approved)) {
                    self.items[i].state = ApprovalState::Consumed;
                    spent = Spent(Some(self.items[i].id.clone()));
                }
                return Ok(spent);
            }
            Policy::Deny => {
                return Err(ApprovalRefusal::Refused(Refusal::Forbidden {
                    tier: RiskTier::Delete,
                    policy: Policy::Deny,
                }));
            }
            Policy::Ask => {}
        }
        let i = match covering(self, None) {
            Some(i) => i,
            None => self.open(
                who,
                file,
                (key, command),
                (ActivityKind::RemoveFile, file.to_owned()),
                at,
            )?,
        };
        let id = self.items[i].id.clone();
        match self.items[i].state {
            ApprovalState::Pending | ApprovalState::Consumed => {
                Err(ApprovalRefusal::Required { id })
            }
            ApprovalState::Denied => Err(ApprovalRefusal::Denied { id }),
            ApprovalState::Expired => Err(ApprovalRefusal::Expired { id }),
            ApprovalState::Approved => {
                self.items[i].state = ApprovalState::Consumed;
                Ok(Spent(Some(id)))
            }
        }
    }

    /// Give back the approval a call spent, when the call failed after that: an approval that [`Approvals::begin_file_delete`]
    /// consumed is Approved again (unless its time ran out meanwhile, when the next scan expires it). Nothing happens
    /// for a call that spent none, or an approval that is not Consumed any more.
    pub fn unspend(&mut self, spent: Spent) {
        if let Some(id) = spent.0
            && let Some(a) = self.items.iter_mut().find(|a| a.id == id)
            && a.state == ApprovalState::Consumed
        {
            a.state = ApprovalState::Approved;
        }
    }

    /// Open a pending approval for `op`, or return the one that already covers it (same workspace, actor, file
    /// and whole op, not yet consumed): asking again never opens a second one.
    pub fn request(
        &mut self,
        who: &Principal,
        file: &str,
        op: &Op,
        at: u64,
    ) -> Result<String, ApprovalRefusal> {
        self.expire_due(at);
        let i = self.slot(who, file, op, at)?;
        Ok(self.items[i].id.clone())
    }

    /// The owner's answer. Only a pending approval takes one, once. `by` is recorded, not checked.
    pub fn decide(
        &mut self,
        id: &str,
        verdict: Verdict,
        by: &str,
        at: u64,
    ) -> Result<&Approval, DecideError> {
        self.expire_due(at);
        let unknown = || DecideError::Unknown { id: id.into() };
        let i = self
            .items
            .iter()
            .position(|a| a.id == id)
            .ok_or_else(unknown)?;
        match self.items[i].state {
            ApprovalState::Pending => {}
            ApprovalState::Expired => return Err(DecideError::Expired { id: id.into() }),
            state => {
                return Err(DecideError::NotPending {
                    id: id.into(),
                    state,
                });
            }
        }
        let state = match verdict {
            Verdict::Approve => ApprovalState::Approved,
            Verdict::Deny => ApprovalState::Denied,
        };
        self.items[i].state = state;
        self.record(i, state, Some(by.to_string()), at);
        Ok(&self.items[i])
    }

    pub fn get(&self, id: &str) -> Option<&Approval> {
        self.items.iter().find(|a| a.id == id)
    }

    /// The latest approval of an actor under a key, in a workspace and file.
    pub fn find(&self, workspace: &str, file: &str, actor: &str, key: &str) -> Option<&Approval> {
        self.items.iter().rev().find(|a| {
            a.workspace == workspace && a.file == file && a.actor == actor && a.key == key
        })
    }

    /// The approvals of `workspace` that wait for the owner, oldest first. An approval past its expiry is
    /// listed until the next `submit`, `decide`, `request` or `prune` marks it Expired.
    pub fn pending(&self, workspace: &str) -> Vec<&Approval> {
        self.items
            .iter()
            .filter(|a| a.workspace == workspace && a.state == ApprovalState::Pending)
            .collect()
    }

    /// Forget what is finished: an approval that is not open, one more ttl after its time (`expires_at`), so a
    /// retry in that while still meets `approval_denied` or `approval_expired`; and the oldest decisions beyond
    /// [`Approvals::MAX_DECISIONS`]. After that the same op can ask again. A caller that runs for long calls this
    /// now and then, so memory is bounded by the rate of asking times twice the ttl.
    pub fn prune(&mut self, at: u64) {
        self.expire_due(at);
        self.items.retain(|a| {
            matches!(a.state, ApprovalState::Pending | ApprovalState::Approved)
                || at < a.expires_at.saturating_add(self.ttl)
        });
        let extra = self.log.len().saturating_sub(Self::MAX_DECISIONS);
        self.log.drain(..extra);
    }

    /// Every decision so far, in order.
    pub fn decisions(&self) -> &[Decision] {
        &self.log
    }

    /// The latest approval of this op (same workspace, actor, file and whole op) that is not consumed, in
    /// `state` when one is given.
    fn matching(
        &self,
        who: &Principal,
        file: &str,
        op: &Op,
        state: Option<ApprovalState>,
    ) -> Option<usize> {
        self.matching_raw(who, file, &op.key, &format!("{op:?}"), state)
    }

    fn matching_raw(
        &self,
        who: &Principal,
        file: &str,
        key: &str,
        command: &str,
        state: Option<ApprovalState>,
    ) -> Option<usize> {
        self.items.iter().rposition(|a| {
            a.workspace == who.workspace
                && a.actor == who.actor
                && a.file == file
                && a.key == key
                && a.command == command
                && a.state != ApprovalState::Consumed
                && state.is_none_or(|s| a.state == s)
        })
    }

    /// The approval covering this op, opened when there is none.
    fn slot(
        &mut self,
        who: &Principal,
        file: &str,
        op: &Op,
        at: u64,
    ) -> Result<usize, ApprovalRefusal> {
        if let Some(i) = self.matching(who, file, op, None) {
            return Ok(i);
        }
        if op.key.chars().count() > Self::MAX_KEY_CHARS {
            // An approval keeps the key (twice); a long one is refused rather than held.
            return Err(ApprovalRefusal::Refused(Refusal::Forbidden {
                tier: RiskTier::Delete,
                policy: Policy::Deny,
            }));
        }
        let (kind, node_id) = ActivityEntry::describe(&op.command);
        self.open(who, file, (&op.key, format!("{op:?}")), (kind, node_id), at)
    }

    /// Open a pending approval and return its place. The caller has checked that none covers the call.
    fn open(
        &mut self,
        who: &Principal,
        file: &str,
        (key, command): (&str, String),
        (kind, node_id): (ActivityKind, String),
        at: u64,
    ) -> Result<usize, ApprovalRefusal> {
        self.check_room(who)?;
        self.issued += 1;
        let id = self.next_id();
        self.items.push(Approval {
            id,
            workspace: who.workspace.clone(),
            actor: who.actor.clone(),
            file: file.into(),
            key: key.into(),
            kind,
            node_id,
            state: ApprovalState::Pending,
            created_at: at,
            expires_at: at.saturating_add(self.ttl),
            command,
        });
        Ok(self.items.len() - 1)
    }

    /// Refuse a new approval when the actor, the workspace or the whole set is at its cap.
    fn check_room(&self, who: &Principal) -> Result<(), ApprovalRefusal> {
        let open =
            |a: &&Approval| matches!(a.state, ApprovalState::Pending | ApprovalState::Approved);
        let in_ws = || {
            self.items
                .iter()
                .filter(open)
                .filter(|a| a.workspace == who.workspace)
        };
        let limit = if self.items.len() >= Self::MAX_ITEMS {
            Self::MAX_ITEMS
        } else if in_ws().filter(|a| a.actor == who.actor).count() >= Self::MAX_OPEN_PER_ACTOR {
            Self::MAX_OPEN_PER_ACTOR
        } else if in_ws().count() >= Self::MAX_OPEN_PER_WORKSPACE {
            Self::MAX_OPEN_PER_WORKSPACE
        } else {
            return Ok(());
        };
        Err(ApprovalRefusal::TooMany {
            limit: limit as u64,
        })
    }

    /// `apr_` and 128 bits: two keyed hashes of the number of approvals opened so far.
    fn next_id(&self) -> String {
        let part = |salt: u8| {
            let mut h = self.keys.build_hasher();
            h.write_u8(salt);
            h.write_u64(self.issued);
            h.finish()
        };
        format!("apr_{:016x}{:016x}", part(1), part(2))
    }

    /// Mark every pending or approved approval that is past its expiry.
    pub(super) fn expire_due(&mut self, at: u64) {
        for i in 0..self.items.len() {
            let a = &mut self.items[i];
            if matches!(a.state, ApprovalState::Pending | ApprovalState::Approved)
                && at >= a.expires_at
            {
                a.state = ApprovalState::Expired;
                self.record(i, ApprovalState::Expired, None, at);
            }
        }
    }

    pub(super) fn record(&mut self, i: usize, state: ApprovalState, by: Option<String>, at: u64) {
        let a = &self.items[i];
        self.log.push(Decision {
            approval: a.id.clone(),
            actor: a.actor.clone(),
            file: a.file.clone(),
            key: a.key.clone(),
            kind: a.kind,
            node_id: a.node_id.clone(),
            state,
            by,
            at,
        });
    }
}
