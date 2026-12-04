//! The `IdentityStore` seam over the memory adapter: each call checks the time and hands over to the module of its subject.

use meldframe_auth::SessionLimits;

use super::MemoryIdentity;
use crate::store::check_time;
use crate::{
    Admission, AttemptName, DisabledPerson, Grant, GrantId, GrantTicket, IdentityError,
    IdentityStore, LoginAttempt, Membership, NewLoginAttempt, NewSession, Person, PersonId, Purged,
    RevokeAnswer, RevokeJob, Session, SessionName, SignIn, SignedIn, Started, Subject, TierCap,
    TokenClaim, Workspace, WorkspaceId,
};

impl IdentityStore for MemoryIdentity {
    fn allow_subject(&mut self, subject: &Subject) -> Result<(), IdentityError> {
        self.allowed.insert(subject.clone());
        Ok(())
    }

    fn is_allowed(&self, subject: &Subject) -> Result<bool, IdentityError> {
        Ok(self.allowed.contains(subject))
    }

    fn sign_in(&mut self, claim: SignIn) -> Result<SignedIn, IdentityError> {
        self.sign_in_impl(claim)
    }

    fn person(&self, id: &PersonId) -> Result<Option<Person>, IdentityError> {
        Ok(self.people.get(id).cloned())
    }

    fn person_by_subject(&self, subject: &Subject) -> Result<Option<Person>, IdentityError> {
        Ok(self
            .by_subject
            .get(subject)
            .and_then(|id| self.people.get(id))
            .cloned())
    }

    fn workspace(&self, id: &WorkspaceId) -> Result<Option<Workspace>, IdentityError> {
        Ok(self.workspaces.get(id).cloned())
    }

    fn memberships_of(&self, person: &PersonId) -> Result<Vec<Membership>, IdentityError> {
        Ok(self
            .memberships
            .iter()
            .filter(|m| &m.person == person)
            .cloned()
            .collect())
    }

    fn disable(&mut self, person: &PersonId, now_ms: u64) -> Result<DisabledPerson, IdentityError> {
        self.disable_impl(person, now_ms)
    }

    fn start_session(
        &mut self,
        new: NewSession,
        now_ms: u64,
        limits: &SessionLimits,
    ) -> Result<Started, IdentityError> {
        self.start(new, now_ms, limits)
    }

    fn find_session(
        &self,
        name: &SessionName,
        now_ms: u64,
        limits: &SessionLimits,
    ) -> Result<Option<Session>, IdentityError> {
        self.find(name, now_ms, limits)
    }

    fn sessions_of(
        &self,
        person: &PersonId,
        now_ms: u64,
        limits: &SessionLimits,
    ) -> Result<Vec<Session>, IdentityError> {
        check_time(now_ms)?;
        Ok(self.live_of(person, now_ms, limits))
    }

    fn touch_session(
        &mut self,
        name: &SessionName,
        at_ms: u64,
        limits: &SessionLimits,
    ) -> Result<(), IdentityError> {
        self.touch(name, at_ms, limits)
    }

    fn end_session(&mut self, name: &SessionName, now_ms: u64) -> Result<bool, IdentityError> {
        check_time(now_ms)?;
        Ok(self.end_one(name, now_ms, crate::EndReason::SignedOut))
    }

    fn end_sessions_of(
        &mut self,
        person: &PersonId,
        now_ms: u64,
    ) -> Result<Vec<SessionName>, IdentityError> {
        check_time(now_ms)?;
        Ok(self.end_all_of(person, now_ms, crate::EndReason::SignedOutEverywhere))
    }

    fn end_for_logout(
        &mut self,
        issuer: &str,
        sub: Option<&str>,
        sid: Option<&str>,
        now_ms: u64,
    ) -> Result<Vec<SessionName>, IdentityError> {
        self.logout(issuer, sub, sid, now_ms)
    }

    fn begin_login(
        &mut self,
        name: &AttemptName,
        attempt: NewLoginAttempt,
        now_ms: u64,
    ) -> Result<(), IdentityError> {
        self.begin(name, attempt, now_ms)
    }

    fn take_login(&mut self, name: &AttemptName) -> Result<Option<LoginAttempt>, IdentityError> {
        Ok(self.attempts.remove(name))
    }

    fn admit_token(
        &mut self,
        claim: &TokenClaim,
        ticket: &GrantTicket,
        now_ms: u64,
    ) -> Result<Admission, IdentityError> {
        self.admit(claim, ticket, now_ms)
    }

    fn grant(&self, id: &GrantId) -> Result<Option<Grant>, IdentityError> {
        Ok(self.grants.iter().find(|g| &g.id == id).cloned())
    }

    fn grants_of(&self, person: &PersonId) -> Result<Vec<Grant>, IdentityError> {
        Ok(self
            .grants
            .iter()
            .filter(|g| &g.person == person)
            .cloned()
            .collect())
    }

    fn approve_grant(
        &mut self,
        person: &PersonId,
        id: &GrantId,
        cap: TierCap,
        now_ms: u64,
    ) -> Result<Grant, IdentityError> {
        self.approve(person, id, cap, now_ms)
    }

    fn deny_grant(
        &mut self,
        person: &PersonId,
        id: &GrantId,
        now_ms: u64,
    ) -> Result<Grant, IdentityError> {
        self.deny(person, id, now_ms)
    }

    fn revoke_grant(
        &mut self,
        person: &PersonId,
        id: &GrantId,
        now_ms: u64,
    ) -> Result<Grant, IdentityError> {
        self.revoke(person, id, now_ms)
    }

    fn allow_again(
        &mut self,
        person: &PersonId,
        id: &GrantId,
        cap: TierCap,
        ticket: &GrantTicket,
        now_ms: u64,
    ) -> Result<Grant, IdentityError> {
        self.allow(person, id, cap, ticket, now_ms)
    }

    fn due_revokes(&self, now_ms: u64, limit: usize) -> Result<Vec<RevokeJob>, IdentityError> {
        self.due(now_ms, limit)
    }

    fn record_revoke(
        &mut self,
        id: &GrantId,
        answer: RevokeAnswer,
        now_ms: u64,
    ) -> Result<Grant, IdentityError> {
        self.record(id, answer, now_ms)
    }

    fn retry_revoke(
        &mut self,
        person: &PersonId,
        id: &GrantId,
        now_ms: u64,
    ) -> Result<Grant, IdentityError> {
        self.retry(person, id, now_ms)
    }

    fn purge(&mut self, now_ms: u64, limits: &SessionLimits) -> Result<Purged, IdentityError> {
        check_time(now_ms)?;
        let sessions = self.sessions.len();
        self.sessions
            .retain(|_, r| r.session.is_live(now_ms, limits));
        let attempts = self.attempts.len();
        self.attempts.retain(|_, a| a.is_live(now_ms));
        Ok(Purged {
            sessions: sessions - self.sessions.len(),
            attempts: attempts - self.attempts.len(),
        })
    }
}
