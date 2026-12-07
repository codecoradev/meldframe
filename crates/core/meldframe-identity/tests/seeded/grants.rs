//! The calls on grants and tokens of the seeded histories, and the invariants of ADR-0022 checked after each call.

use std::collections::BTreeSet;

use meldframe_identity::{
    Admission, ClientId, Grant, GrantId, GrantState, IdentityStore, IdpRevoke, LEEWAY_MS,
    MAX_GRANTS_PER_PERSON, RevokeAnswer, TierCap, TokenClaim,
};

use crate::sim::{CLIENTS, HOUR, Sim};

impl Sim {
    pub(crate) fn token(&mut self) {
        let p = self.person();
        let client = CLIENTS[usize::try_from(self.rng.below(4)).unwrap()];
        let iat = (self.now + self.rng.below(2 * 60_000)).saturating_sub(self.rng.below(3 * HOUR));
        self.token_with(p, client, iat);
    }

    /// A token of person `p` for `client`, issued at `iat`, judged now.
    pub(crate) fn token_with(&mut self, p: usize, client: &str, iat: u64) {
        let claim = TokenClaim {
            subject: self.people[p].person.subject.clone(),
            client: ClientId::new(client).unwrap(),
            iat_ms: iat,
        };
        let ticket = self.ticket();
        let before = self.grants(p);
        let pair_before: Vec<&Grant> = before
            .iter()
            .filter(|g| g.client.as_str() == client)
            .collect();
        let denied = pair_before.last().is_some_and(|g| {
            g.state == GrantState::Revoked
                && g.confirmed_ms.is_none()
                && pair_before.iter().all(|x| !x.state.is_live())
        });
        let verdict = self.store.admit_token(&claim, &ticket, self.now).unwrap();
        match verdict {
            Admission::Disabled => {
                assert!(self.disabled.contains(&p), "seed {}: disabled", self.seed)
            }
            Admission::RequiresSignIn => self.fail("a person of the store needs no sign-in"),
            Admission::Limit => {
                let live = before.iter().filter(|g| g.state.is_live()).count();
                if live < MAX_GRANTS_PER_PERSON {
                    self.fail("a limit under the cap");
                }
                if self.grants(p).len() != before.len() {
                    self.fail("a limit wrote a row");
                }
            }
            Admission::Pending { created, .. } => {
                if created && pair_before.iter().any(|g| g.state == GrantState::Revoked) {
                    self.hit("pending_after_revoke");
                }
                self.hit("pending");
                let after = self.grants(p).len();
                if after != before.len() + usize::from(created) {
                    self.fail("a pending grant changed the rows by the wrong number");
                }
                if denied {
                    self.fail("a denied pair made a pending grant");
                }
            }
            Admission::Revoked(g) => {
                self.hit(if denied {
                    "refused_denied"
                } else if g.state.is_live() {
                    "refused_by_bound"
                } else {
                    "refused_confirmed_early"
                });
                if self.store.grant(&g.id).unwrap().is_none() {
                    self.fail("a refusal names a grant that is not there");
                }
            }
            Admission::Active(g) => {
                self.hit("active");
                if pair_before.iter().any(|x| x.state == GrantState::Revoked) {
                    self.hit("active_after_revoke");
                }
                self.active(p, client, iat, &g, denied);
            }
        }
    }

    /// The deny: a token admitted as an active grant is later than every earlier revoke and confirmation of its pair by
    /// the leeway, and the pair was not denied.
    pub(crate) fn active(&self, p: usize, client: &str, iat: u64, g: &Grant, denied: bool) {
        if denied {
            self.fail("a denied pair admitted a token");
        }
        if g.state != GrantState::Active
            || g.client.as_str() != client
            || g.person != self.people[p].person.id
        {
            self.fail("an admitted grant is not the active grant of the pair");
        }
        for r in self
            .grants(p)
            .iter()
            .filter(|r| r.client.as_str() == client && r.id != g.id)
        {
            let floor = r
                .revoked_ms
                .into_iter()
                .chain(r.confirmed_ms)
                .max()
                .unwrap_or(0);
            if iat <= floor + LEEWAY_MS {
                self.fail(&format!(
                    "a token of {iat} acted as a later grant of a pair revoked at {floor}"
                ));
            }
        }
    }

    pub(crate) fn approve(&mut self) {
        let p = self.person();
        if let Some(g) = self.pick_grant(p) {
            let cap = TierCap::read_only();
            let id = self.people[p].person.id.clone();
            let _ = self.store.approve_grant(&id, &g.id, cap, self.now);
        }
    }

    pub(crate) fn deny(&mut self) {
        let p = self.person();
        if let Some(g) = self.pick_grant(p) {
            let id = self.people[p].person.id.clone();
            let _ = self.store.deny_grant(&id, &g.id, self.now);
        }
    }

    pub(crate) fn revoke(&mut self) {
        let p = self.person();
        if let Some(g) = self.pick_grant(p) {
            let id = self.people[p].person.id.clone();
            let _ = self.store.revoke_grant(&id, &g.id, self.now);
        }
    }

    pub(crate) fn record(&mut self) {
        let due = self.store.due_revokes(self.now, 8).unwrap();
        let job = if due.is_empty() || self.rng.below(5) == 0 {
            let p = self.person();
            self.pick_grant(p).map(|g| g.id)
        } else {
            Some(
                due[usize::try_from(self.rng.below(due.len() as u64)).unwrap()]
                    .grant
                    .clone(),
            )
        };
        if let Some(id) = job {
            let answer = if self.rng.below(3) == 0 {
                RevokeAnswer::Confirmed
            } else {
                RevokeAnswer::NotConfirmed
            };
            self.record_with(&id, answer);
        }
    }

    /// The provider's answer to the call of grant `id`, recorded now.
    pub(crate) fn record_with(&mut self, id: &GrantId, answer: RevokeAnswer) -> Grant {
        let done = self.store.record_revoke(id, answer, self.now).unwrap();
        match done.idp_revoke {
            IdpRevoke::Confirmed => self.hit("confirmed"),
            IdpRevoke::Failed => self.hit("failed"),
            _ => {}
        }
        done
    }

    pub(crate) fn allow_again(&mut self) {
        let p = self.person();
        if let Some(g) = self.pick_grant(p) {
            self.allow_again_of(p, &g);
        }
    }

    /// Person `p` presses Allow again on grant `g`; true when the store allowed it.
    pub(crate) fn allow_again_of(&mut self, p: usize, g: &Grant) -> bool {
        let id = self.people[p].person.id.clone();
        let ticket = self.ticket();
        let cap = TierCap::read_only();
        let allowed = self
            .store
            .allow_again(&id, &g.id, cap, &ticket, self.now)
            .is_ok();
        if allowed {
            self.hit("allow_again");
            let queued = |x: &Grant| matches!(x.idp_revoke, IdpRevoke::Queued | IdpRevoke::Failed);
            let owed = self
                .grants(p)
                .iter()
                .any(|x| x.client == g.client && queued(x));
            if owed {
                self.fail("a call is still owed for a pair that was allowed again");
            }
        }
        allowed
    }

    pub(crate) fn retry(&mut self) {
        let p = self.person();
        if let Some(g) = self.pick_grant(p) {
            let id = self.people[p].person.id.clone();
            let _ = self.store.retry_revoke(&id, &g.id, self.now);
        }
    }

    pub(crate) fn check_grants(&mut self, p: usize) {
        let rows = self.grants(p);
        let known = self
            .known_grants
            .entry(self.people[p].person.id.clone())
            .or_default();
        if rows.len() < *known {
            self.fail("a grant was removed");
        }
        *known = rows.len();
        let ids: BTreeSet<&GrantId> = rows.iter().map(|g| &g.id).collect();
        if ids.len() != rows.len() {
            self.fail("two grants have one id");
        }
        if rows.iter().filter(|g| g.state.is_live()).count() > MAX_GRANTS_PER_PERSON {
            self.fail("more live grants than the cap of a person");
        }
        for client in CLIENTS {
            if rows
                .iter()
                .filter(|g| g.client.as_str() == client && g.state.is_live())
                .count()
                > 1
            {
                self.fail("two live grants for one pair");
            }
        }
        for g in &rows {
            self.check_row(g);
        }
    }

    pub(crate) fn check_row(&self, g: &Grant) {
        let revoked = g.state == GrantState::Revoked;
        if revoked != (g.revoked_ms.is_some() && g.revoke_reason.is_some()) {
            self.fail("a revoke time and reason go with the state revoked only");
        }
        if !revoked && (g.idp_revoke != IdpRevoke::None || g.confirmed_ms.is_some()) {
            self.fail("a live grant owes or has a call to the provider");
        }
        if let (Some(c), Some(r)) = (g.confirmed_ms, g.revoked_ms)
            && c < r
        {
            self.fail("a confirmation precedes its revoke");
        }
        let queued = g.idp_revoke == IdpRevoke::Queued;
        if queued != g.next_attempt_ms.is_some() {
            self.fail("a queued call has a time and no other has");
        }
        if (g.idp_revoke == IdpRevoke::Confirmed) != g.confirmed_ms.is_some() {
            self.fail("a confirmed call has a confirmation time and no other has");
        }
    }

    pub(crate) fn check_queue(&self) {
        let due = self.store.due_revokes(self.now, 1_000).unwrap();
        let listed: BTreeSet<GrantId> = due.iter().map(|j| j.grant.clone()).collect();
        let mut owed = BTreeSet::new();
        for p in 0..3 {
            for g in self.grants(p) {
                let due_now = g.idp_revoke == IdpRevoke::Queued
                    && g.next_attempt_ms.is_some_and(|t| t <= self.now);
                if due_now {
                    owed.insert(g.id);
                }
            }
        }
        if listed != owed {
            self.fail("the calls that are due are not the queued calls whose time has come");
        }
        let times: Vec<u64> = due.iter().map(|j| j.due_ms).collect();
        if times.windows(2).any(|w| w[0] > w[1]) {
            self.fail("the calls that are due are not earliest first");
        }
    }
}
