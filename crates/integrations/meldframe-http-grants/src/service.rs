//! What a person's decision does: the grant table first, then what follows from it.
//!
//! Every method is synchronous and blocks on the store (the Postgres adapter runs on a runtime of its own), so the routes
//! call it on the blocking pool under the call's slot and time limit. The order is the ADR's: the table is written first, and
//! only an answer of the table is followed by anything else; a table that cannot record the decision answers `503` and
//! nothing else happens.

use crate::hooks::{Audit, Event, OnEnded, Wake};
use meldframe_auth::{LiveGrants, WallClock};
use meldframe_identity::{
    Grant, GrantId, GrantState, GrantTicket, ID_ENTROPY, IdentityError, IdentityStore, PersonId,
    TierCap,
};
use std::sync::{Arc, Mutex};

/// The bytes of entropy of the id of the grant that an Allow again may make, drawn by the host for every call that might
/// make one. A source that gives the same bytes twice gives two grants one id, and the store refuses the second.
pub type Entropy = Arc<dyn Fn() -> [u8; ID_ENTROPY] + Send + Sync>;

/// The person who decides: their id and the workspace their credential holds. A grant of any other workspace or person is
/// not theirs, and the table and this check both say so.
#[derive(Debug, Clone)]
pub(crate) struct Decider {
    pub(crate) person: PersonId,
    pub(crate) workspace: String,
}

/// The decisions of the grants routes, over a grant table.
pub struct Grants<S> {
    store: Arc<Mutex<S>>,
    clock: WallClock,
    entropy: Entropy,
    live: Arc<LiveGrants>,
    audit: Option<Audit>,
    ended: Option<OnEnded>,
    wake: Option<Wake>,
}

impl<S> std::fmt::Debug for Grants<S> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Grants").finish_non_exhaustive()
    }
}

impl<S: IdentityStore + Send + 'static> Grants<S> {
    /// The decisions over `store` (shared with the bearer resolver and the cookie lookup, which read the same table), at
    /// the time of `clock`. `live` is the index the resolver binds the sockets of an agent's tokens in: ending a grant ends
    /// them. `entropy` makes the id of the grant an Allow again may create.
    pub fn new(
        store: Arc<Mutex<S>>,
        clock: WallClock,
        entropy: Entropy,
        live: Arc<LiveGrants>,
    ) -> Self {
        Grants {
            store,
            clock,
            entropy,
            live,
            audit: None,
            ended: None,
            wake: None,
        }
    }

    /// The same, telling `audit` of each decision, for the auth log (`auth_events`).
    pub fn audited(mut self, audit: Audit) -> Self {
        self.audit = Some(audit);
        self
    }

    /// The same, calling `ended` for each grant a decision ends, to deny the approvals its agent still has open.
    pub fn on_ended(mut self, ended: OnEnded) -> Self {
        self.ended = Some(ended);
        self
    }

    /// The same, calling `wake` when a call to the identity provider has just been queued, so that the worker does not wait
    /// for its tick.
    pub fn on_revoke_queued(mut self, wake: Wake) -> Self {
        self.wake = Some(wake);
        self
    }

    fn now(&self) -> u64 {
        (self.clock)()
    }

    /// The grant `id` if it is this person's, in this workspace: anything else is the same as no grant at all.
    fn mine(store: &S, who: &Decider, id: &GrantId) -> Result<Grant, IdentityError> {
        match store.grant(id)? {
            Some(g) if g.person == who.person && g.workspace.as_str() == who.workspace => Ok(g),
            _ => Err(IdentityError::UnknownGrant),
        }
    }

    fn locked<T>(
        &self,
        run: impl FnOnce(&mut S) -> Result<T, IdentityError>,
    ) -> Result<T, IdentityError> {
        // A lock a panic poisoned is a store that cannot answer: nobody's decision is recorded on a guess.
        let mut store = self.store.lock().map_err(|_| IdentityError::Unavailable)?;
        run(&mut store)
    }

    fn told(
        &self,
        kind: &'static str,
        code: &'static str,
        who: &Decider,
        grant: &Grant,
        at_ms: u64,
    ) {
        if let Some(audit) = &self.audit {
            audit(&Event {
                kind,
                code,
                person: who.person.clone(),
                workspace: grant.workspace.clone(),
                grant: grant.id.clone(),
                at_ms,
            });
        }
    }

    /// What follows the end of a grant, after the table says it ended: its sockets close, and its agent's open approvals are
    /// denied. Safe to repeat.
    fn ended(&self, grant: &Grant) {
        self.live.end(grant.id.as_str());
        if let Some(ended) = &self.ended {
            ended(grant);
        }
    }

    /// Every grant of the person in the workspace of their credential, other workspaces' left out.
    pub(crate) fn list(&self, who: &Decider) -> Result<Vec<Grant>, IdentityError> {
        let all = self.locked(|s| s.grants_of(&who.person))?;
        Ok(all
            .into_iter()
            .filter(|g| g.workspace.as_str() == who.workspace)
            .collect())
    }

    /// Approve a pending grant with `cap`: it is active, and its agent's next call is let in within the cap.
    pub(crate) fn approve(
        &self,
        who: &Decider,
        id: &GrantId,
        cap: TierCap,
    ) -> Result<Grant, IdentityError> {
        let now = self.now();
        let grant = self.locked(|s| {
            Self::mine(s, who, id)?;
            s.approve_grant(&who.person, id, cap, now)
        })?;
        self.told("grant_approved", "approved", who, &grant, now);
        Ok(grant)
    }

    /// Deny a pending grant: it is revoked, no call is owed to the provider, and the pair stays denied until the person
    /// allows the client again.
    pub(crate) fn deny(&self, who: &Decider, id: &GrantId) -> Result<Grant, IdentityError> {
        let now = self.now();
        let grant = self.locked(|s| {
            Self::mine(s, who, id)?;
            s.deny_grant(&who.person, id, now)
        })?;
        self.ended(&grant);
        self.told("grant_revoked", "denied", who, &grant, now);
        Ok(grant)
    }

    /// Revoke an active grant: the table first, then the index and the sockets. The same call again changes nothing and
    /// writes nothing more to the log, though it does close what is still open.
    pub(crate) fn revoke(&self, who: &Decider, id: &GrantId) -> Result<Grant, IdentityError> {
        let now = self.now();
        let (before, grant) = self.locked(|s| {
            let before = Self::mine(s, who, id)?;
            let after = s.revoke_grant(&who.person, id, now)?;
            Ok((before, after))
        })?;
        if before.state == GrantState::Revoked {
            self.live.end(grant.id.as_str());
        } else {
            self.ended(&grant);
            self.told("grant_revoked", "revoked", who, &grant, now);
            self.queued();
        }
        Ok(grant)
    }

    /// Ask for another call to the identity provider now: the person forces it for a grant whose calls failed or are
    /// still queued, and the count of attempts starts again. A call that is confirmed, cancelled or never owed is
    /// `NotRetryable`, and a grant that is not revoked is `WrongState`.
    pub(crate) fn retry_revoke(&self, who: &Decider, id: &GrantId) -> Result<Grant, IdentityError> {
        let now = self.now();
        let grant = self.locked(|s| {
            Self::mine(s, who, id)?;
            s.retry_revoke(&who.person, id, now)
        })?;
        self.told("idp_revoke", "retry_requested", who, &grant, now);
        self.queued();
        Ok(grant)
    }

    fn queued(&self) {
        if let Some(wake) = &self.wake {
            wake();
        }
    }

    /// Allow a revoked client again with `cap`: a new active grant (or the pending one approved), a bound at this moment so
    /// that no token from before it acts as the new grant, and the calls still owed to the provider cancelled.
    pub(crate) fn allow_again(
        &self,
        who: &Decider,
        id: &GrantId,
        cap: TierCap,
    ) -> Result<Grant, IdentityError> {
        let now = self.now();
        let ticket_id = GrantId::from_entropy(&(self.entropy)());
        let grant = self.locked(|s| {
            let old = Self::mine(s, who, id)?;
            // The new grant keeps the name the person knew the client by.
            let ticket = GrantTicket {
                id: ticket_id,
                name: Some(old.label),
            };
            s.allow_again(&who.person, id, cap, &ticket, now)
        })?;
        self.told("grant_allowed_again", "allowed_again", who, &grant, now);
        Ok(grant)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use meldframe_auth::RevocationBus;
    use meldframe_identity::{
        ClientId, MemoryIdentity, NewIds, SignIn, SignupPolicy, Subject, TokenClaim,
    };

    /// The same person asking with a credential of another workspace is not the owner of the grant: a credential holds
    /// one workspace, and the table's own check is not the only one.
    #[test]
    fn a_grant_of_another_workspace_is_not_theirs_even_for_the_same_person() {
        let mut memory = MemoryIdentity::new();
        let subject = Subject::new("https://idp.example", "ada").unwrap();
        let signed = memory
            .sign_in(SignIn::new(
                subject.clone(),
                "Ada",
                NewIds::from_entropy(&[7; 26]),
                SignupPolicy::Open { max_people: 10 },
            ))
            .unwrap();
        let ticket = GrantTicket {
            id: GrantId::from_entropy(&[1; ID_ENTROPY]),
            name: None,
        };
        let claim = TokenClaim {
            subject,
            client: ClientId::new("agent_client").unwrap(),
            iat_ms: 1,
        };
        memory.admit_token(&claim, &ticket, 2).unwrap();
        let id = ticket.id;
        let store = Arc::new(Mutex::new(memory));
        let grants = Grants::new(
            store.clone(),
            Arc::new(|| 10),
            Arc::new(|| [2; ID_ENTROPY]),
            Arc::new(LiveGrants::new(Arc::new(RevocationBus::new()))),
        );
        let mine = Decider {
            person: signed.person.id.clone(),
            workspace: signed.workspace.as_str().to_owned(),
        };
        let elsewhere = Decider {
            workspace: "ws_somewhere_else".to_owned(),
            ..mine.clone()
        };
        assert_eq!(grants.list(&mine).unwrap().len(), 1);
        assert!(grants.list(&elsewhere).unwrap().is_empty());
        let cap = TierCap::read_only();
        assert!(matches!(
            grants.approve(&elsewhere, &id, cap),
            Err(IdentityError::UnknownGrant)
        ));
        assert!(matches!(
            grants.deny(&elsewhere, &id),
            Err(IdentityError::UnknownGrant)
        ));
        assert!(matches!(
            grants.revoke(&elsewhere, &id),
            Err(IdentityError::UnknownGrant)
        ));
        assert!(matches!(
            grants.allow_again(&elsewhere, &id, cap),
            Err(IdentityError::UnknownGrant)
        ));
        assert!(matches!(
            grants.retry_revoke(&elsewhere, &id),
            Err(IdentityError::UnknownGrant)
        ));
        assert!(
            matches!(
                grants.retry_revoke(&mine, &id),
                Err(IdentityError::WrongState(GrantState::Pending))
            ),
            "its owner is told what state it is in, which the other workspace is not"
        );
        let state = store.lock().unwrap().grant(&id).unwrap().unwrap().state;
        assert_eq!(state, GrantState::Pending, "nothing changed");
        assert!(grants.approve(&mine, &id, cap).is_ok());
    }
}
