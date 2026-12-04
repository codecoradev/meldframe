//! The grants of the memory adapter. The decisions are `grant_rules`'; this file reads the rows, asks, and writes.

use super::MemoryIdentity;
use crate::store::check_time;
use crate::{
    Admission, Grant, GrantId, GrantState, GrantTicket, IdentityError, IdpRevoke, PersonId,
    RevokeAnswer, RevokeJob, RevokeReason, TierCap, TokenClaim, Verdict, WorkspaceId,
    allow_again_bound, approval_bound, grant_label, judge, last_used_due, next_retry, slot_free,
};

impl MemoryIdentity {
    /// The rows of one (person, client) pair, oldest first.
    fn pair_of(&self, grant: &Grant) -> Vec<Grant> {
        let key = grant.client_hash();
        self.grants
            .iter()
            .filter(|g| g.person == grant.person && g.client_hash() == key)
            .cloned()
            .collect()
    }

    /// How many grants the person and the workspace hold that are pending or active.
    fn live_counts(&self, person: &PersonId, workspace: &WorkspaceId) -> (usize, usize) {
        let live = |g: &&Grant| g.state.is_live();
        let of_person = self
            .grants
            .iter()
            .filter(live)
            .filter(|g| &g.person == person)
            .count();
        let of_workspace = self
            .grants
            .iter()
            .filter(live)
            .filter(|g| &g.workspace == workspace)
            .count();
        (of_person, of_workspace)
    }

    /// The position of a grant that belongs to `person`; any other is unknown, so a person cannot tell another's from a
    /// grant that is not there.
    fn owned(&self, person: &PersonId, id: &GrantId) -> Result<usize, IdentityError> {
        self.grants
            .iter()
            .position(|g| &g.id == id && &g.person == person)
            .ok_or(IdentityError::UnknownGrant)
    }

    /// The same grant, to write.
    fn owned_mut(&mut self, person: &PersonId, id: &GrantId) -> Result<&mut Grant, IdentityError> {
        let at = self.owned(person, id)?;
        Ok(&mut self.grants[at])
    }

    /// A person who is not disabled; a disabled one is refused, an unknown one is nobody.
    fn enabled(&self, person: &PersonId) -> Result<(), IdentityError> {
        match self.people.get(person) {
            Some(p) if p.is_disabled() => Err(IdentityError::Disabled),
            Some(_) => Ok(()),
            None => Err(IdentityError::UnknownPerson),
        }
    }

    /// A new grant, pending, with no bound but the one it inherits.
    fn pending_grant(
        &self,
        claim: &TokenClaim,
        ticket: &GrantTicket,
        person: &PersonId,
        workspace: WorkspaceId,
        not_before_ms: Option<u64>,
        now: u64,
    ) -> Grant {
        Grant {
            id: ticket.id.clone(),
            person: person.clone(),
            workspace,
            client: claim.client.clone(),
            label: grant_label(ticket.name.as_deref(), &claim.client),
            state: GrantState::Pending,
            cap: TierCap::read_only(),
            created_ms: now,
            last_used_ms: None,
            revoked_ms: None,
            revoke_reason: None,
            confirmed_ms: None,
            idp_revoke: IdpRevoke::None,
            attempts: 0,
            next_attempt_ms: None,
            not_before_ms,
        }
    }

    pub(super) fn admit(
        &mut self,
        claim: &TokenClaim,
        ticket: &GrantTicket,
        now: u64,
    ) -> Result<Admission, IdentityError> {
        check_time(now)?;
        check_time(claim.iat_ms)?;
        let Some(person) = self
            .by_subject
            .get(&claim.subject)
            .and_then(|id| self.people.get(id))
        else {
            return Ok(Admission::RequiresSignIn);
        };
        if person.is_disabled() {
            return Ok(Admission::Disabled);
        }
        let person = person.id.clone();
        let key = claim.client.hash();
        let pair: Vec<Grant> = self
            .grants
            .iter()
            .filter(|g| g.person == person && g.client_hash() == key)
            .cloned()
            .collect();
        match judge(&pair, claim.iat_ms) {
            Verdict::Refused(g) => Ok(Admission::Revoked(g.clone())),
            Verdict::Pending(g) => Ok(Admission::Pending {
                grant: g.clone(),
                created: false,
            }),
            Verdict::Active(g) => {
                let at = self.grants.iter().position(|row| row.id == g.id);
                let row = &mut self.grants[at.ok_or(IdentityError::Unavailable)?];
                if last_used_due(row.last_used_ms, now) {
                    row.last_used_ms = Some(now);
                }
                Ok(Admission::Active(row.clone()))
            }
            Verdict::New { not_before_ms } => {
                let workspace = self.personal(&person).ok_or(IdentityError::Unavailable)?;
                let (of_person, of_workspace) = self.live_counts(&person, &workspace);
                if !slot_free(of_person, of_workspace) {
                    return Ok(Admission::Limit);
                }
                if self.grants.iter().any(|g| g.id == ticket.id) {
                    return Err(IdentityError::IdTaken);
                }
                let grant =
                    self.pending_grant(claim, ticket, &person, workspace, not_before_ms, now);
                self.grants.push(grant.clone());
                Ok(Admission::Pending {
                    grant,
                    created: true,
                })
            }
        }
    }

    pub(super) fn approve(
        &mut self,
        person: &PersonId,
        id: &GrantId,
        cap: TierCap,
        now: u64,
    ) -> Result<Grant, IdentityError> {
        check_time(now)?;
        let at = self.owned(person, id)?;
        self.enabled(person)?;
        let state = self.grants[at].state;
        if state != GrantState::Pending {
            return Err(IdentityError::WrongState(state));
        }
        let bound = approval_bound(&self.pair_of(&self.grants[at]), id, now);
        let row = &mut self.grants[at];
        row.state = GrantState::Active;
        row.cap = cap;
        row.not_before_ms = bound;
        Ok(row.clone())
    }

    pub(super) fn deny(
        &mut self,
        person: &PersonId,
        id: &GrantId,
        now: u64,
    ) -> Result<Grant, IdentityError> {
        check_time(now)?;
        let row = self.owned_mut(person, id)?;
        if row.state != GrantState::Pending {
            return Err(IdentityError::WrongState(row.state));
        }
        row.state = GrantState::Revoked;
        row.revoked_ms = Some(now);
        row.revoke_reason = Some(RevokeReason::Denied);
        Ok(row.clone())
    }

    /// Mark a live grant revoked at `now`; an approved one queues the call to the provider, due at once.
    fn end_grant(row: &mut Grant, now: u64, reason: RevokeReason) {
        let approved = row.state == GrantState::Active;
        row.state = GrantState::Revoked;
        row.revoked_ms = Some(now);
        row.revoke_reason = Some(reason);
        if approved {
            row.idp_revoke = IdpRevoke::Queued;
            row.attempts = 0;
            row.next_attempt_ms = Some(now);
        }
    }

    pub(super) fn revoke(
        &mut self,
        person: &PersonId,
        id: &GrantId,
        now: u64,
    ) -> Result<Grant, IdentityError> {
        check_time(now)?;
        let row = self.owned_mut(person, id)?;
        match row.state {
            GrantState::Pending => return Err(IdentityError::WrongState(GrantState::Pending)),
            GrantState::Active => Self::end_grant(row, now, RevokeReason::Revoked),
            GrantState::Revoked => {}
        }
        Ok(row.clone())
    }

    /// Revoke every live grant of a person, for a person who was disabled; the ids of those that were live.
    pub(super) fn revoke_all_of(&mut self, person: &PersonId, now: u64) -> Vec<GrantId> {
        let mut ended = Vec::new();
        for row in self
            .grants
            .iter_mut()
            .filter(|g| &g.person == person && g.state.is_live())
        {
            Self::end_grant(row, now, RevokeReason::PersonDisabled);
            ended.push(row.id.clone());
        }
        ended
    }

    pub(super) fn allow(
        &mut self,
        person: &PersonId,
        id: &GrantId,
        cap: TierCap,
        ticket: &GrantTicket,
        now: u64,
    ) -> Result<Grant, IdentityError> {
        check_time(now)?;
        let at = self.owned(person, id)?;
        self.enabled(person)?;
        let old = self.grants[at].clone();
        if old.state != GrantState::Revoked {
            return Err(IdentityError::WrongState(old.state));
        }
        let pair = self.pair_of(&old);
        let bound = allow_again_bound(&pair, now);
        let live = pair.iter().find(|g| g.state.is_live()).cloned();
        // Everything that can refuse is asked before anything is written.
        match &live {
            Some(g) if g.state == GrantState::Active => {
                return Err(IdentityError::WrongState(GrantState::Active));
            }
            Some(_) => {}
            None => {
                let (of_person, of_workspace) = self.live_counts(person, &old.workspace);
                if !slot_free(of_person, of_workspace) {
                    return Err(IdentityError::GrantLimit);
                }
                if self.grants.iter().any(|g| g.id == ticket.id) {
                    return Err(IdentityError::IdTaken);
                }
            }
        }
        let key = old.client_hash();
        for row in self
            .grants
            .iter_mut()
            .filter(|g| &g.person == person && g.client_hash() == key)
        {
            if matches!(row.idp_revoke, IdpRevoke::Queued | IdpRevoke::Failed) {
                row.idp_revoke = IdpRevoke::Cancelled;
                row.next_attempt_ms = None;
            }
        }
        if let Some(pending) = live {
            let row = self.owned_mut(person, &pending.id)?;
            row.state = GrantState::Active;
            row.cap = cap;
            row.not_before_ms = Some(bound);
            return Ok(row.clone());
        }
        let claim = TokenClaim {
            subject: self
                .people
                .get(person)
                .ok_or(IdentityError::UnknownPerson)?
                .subject
                .clone(),
            client: old.client.clone(),
            iat_ms: 0,
        };
        let mut grant = self.pending_grant(
            &claim,
            ticket,
            person,
            old.workspace.clone(),
            Some(bound),
            now,
        );
        grant.state = GrantState::Active;
        grant.cap = cap;
        if ticket.name.is_none() {
            grant.label = old.label;
        }
        self.grants.push(grant.clone());
        Ok(grant)
    }

    pub(super) fn due(&self, now: u64, limit: usize) -> Result<Vec<RevokeJob>, IdentityError> {
        check_time(now)?;
        let mut due: Vec<(u64, usize)> = self
            .grants
            .iter()
            .enumerate()
            .filter(|(_, g)| g.state == GrantState::Revoked && g.idp_revoke == IdpRevoke::Queued)
            .filter_map(|(at, g)| g.next_attempt_ms.filter(|t| *t <= now).map(|t| (t, at)))
            .collect();
        due.sort();
        let jobs = due
            .into_iter()
            .filter_map(|(due_ms, at)| {
                let g = &self.grants[at];
                let subject = self.people.get(&g.person)?.subject.clone();
                Some(RevokeJob {
                    grant: g.id.clone(),
                    subject,
                    client: g.client.clone(),
                    attempts: g.attempts,
                    due_ms,
                })
            })
            .take(limit)
            .collect();
        Ok(jobs)
    }

    pub(super) fn record(
        &mut self,
        id: &GrantId,
        answer: RevokeAnswer,
        now: u64,
    ) -> Result<Grant, IdentityError> {
        check_time(now)?;
        let row = self
            .grants
            .iter_mut()
            .find(|g| &g.id == id)
            .ok_or(IdentityError::UnknownGrant)?;
        if row.state != GrantState::Revoked || row.idp_revoke != IdpRevoke::Queued {
            return Ok(row.clone());
        }
        row.attempts = row.attempts.saturating_add(1);
        match answer {
            RevokeAnswer::Confirmed => {
                row.idp_revoke = IdpRevoke::Confirmed;
                // Never before the revoke it confirms: a clock that went back must not make the bound smaller.
                row.confirmed_ms = Some(now.max(row.revoked_ms.unwrap_or(now)));
                row.next_attempt_ms = None;
            }
            RevokeAnswer::NotConfirmed => {
                let revoked = row.revoked_ms.unwrap_or(now);
                row.next_attempt_ms = next_retry(revoked, row.attempts, now);
                if row.next_attempt_ms.is_none() {
                    row.idp_revoke = IdpRevoke::Failed;
                }
            }
        }
        Ok(row.clone())
    }

    pub(super) fn retry(
        &mut self,
        person: &PersonId,
        id: &GrantId,
        now: u64,
    ) -> Result<Grant, IdentityError> {
        check_time(now)?;
        let row = self.owned_mut(person, id)?;
        if row.state != GrantState::Revoked {
            return Err(IdentityError::WrongState(row.state));
        }
        if !matches!(row.idp_revoke, IdpRevoke::Queued | IdpRevoke::Failed) {
            return Err(IdentityError::NotRetryable(row.idp_revoke));
        }
        row.idp_revoke = IdpRevoke::Queued;
        row.attempts = 0;
        row.next_attempt_ms = Some(now);
        Ok(row.clone())
    }
}
