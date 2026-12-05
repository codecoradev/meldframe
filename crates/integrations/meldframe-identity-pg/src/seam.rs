//! `IdentityStore` over Postgres: each method runs the `async` twin of its module on the store's own runtime
//! (`PgStore::block_on`), as every method of the log's `Store` does, so the seam stays synchronous and a call from a task
//! of a multi-threaded runtime does not panic.

use meldframe_auth::SessionLimits;
use meldframe_identity::{
    Admission, AttemptName, DisabledPerson, Grant, GrantId, GrantTicket, IdentityError,
    IdentityStore, LoginAttempt, Membership, NewLoginAttempt, NewSession, Person, PersonId, Purged,
    RevokeAnswer, RevokeJob, Session, SessionName, SignIn, SignedIn, Started, Subject, TierCap,
    TokenClaim, Workspace, WorkspaceId,
};

use crate::PgIdentity;

impl IdentityStore for PgIdentity {
    fn allow_subject(&mut self, subject: &Subject) -> Result<(), IdentityError> {
        self.run(self.allow_subject_async(subject))
    }

    fn is_allowed(&self, subject: &Subject) -> Result<bool, IdentityError> {
        self.run(self.is_allowed_async(subject))
    }

    fn sign_in(&mut self, claim: SignIn) -> Result<SignedIn, IdentityError> {
        self.run(self.sign_in_async(claim))
    }

    fn person(&self, id: &PersonId) -> Result<Option<Person>, IdentityError> {
        self.run(self.person_async(id))
    }

    fn person_by_subject(&self, subject: &Subject) -> Result<Option<Person>, IdentityError> {
        self.run(self.person_by_subject_async(subject))
    }

    fn workspace(&self, id: &WorkspaceId) -> Result<Option<Workspace>, IdentityError> {
        self.run(self.workspace_async(id))
    }

    fn memberships_of(&self, person: &PersonId) -> Result<Vec<Membership>, IdentityError> {
        self.run(self.memberships_of_async(person))
    }

    fn disable(&mut self, person: &PersonId, now_ms: u64) -> Result<DisabledPerson, IdentityError> {
        self.run(self.disable_async(person, now_ms))
    }

    fn start_session(
        &mut self,
        new: NewSession,
        now_ms: u64,
        limits: &SessionLimits,
    ) -> Result<Started, IdentityError> {
        self.run(self.start_session_async(new, now_ms, limits))
    }

    fn find_session(
        &self,
        name: &SessionName,
        now_ms: u64,
        limits: &SessionLimits,
    ) -> Result<Option<Session>, IdentityError> {
        self.run(self.find_session_async(name, now_ms, limits))
    }

    fn sessions_of(
        &self,
        person: &PersonId,
        now_ms: u64,
        limits: &SessionLimits,
    ) -> Result<Vec<Session>, IdentityError> {
        self.run(self.sessions_of_async(person, now_ms, limits))
    }

    fn touch_session(
        &mut self,
        name: &SessionName,
        at_ms: u64,
        limits: &SessionLimits,
    ) -> Result<(), IdentityError> {
        self.run(self.touch_session_async(name, at_ms, limits))
    }

    fn end_session(&mut self, name: &SessionName, now_ms: u64) -> Result<bool, IdentityError> {
        self.run(self.end_session_async(name, now_ms))
    }

    fn end_sessions_of(
        &mut self,
        person: &PersonId,
        now_ms: u64,
    ) -> Result<Vec<SessionName>, IdentityError> {
        self.run(self.end_sessions_of_async(person, now_ms))
    }

    fn end_for_logout(
        &mut self,
        issuer: &str,
        sub: Option<&str>,
        sid: Option<&str>,
        now_ms: u64,
    ) -> Result<Vec<SessionName>, IdentityError> {
        self.run(self.end_for_logout_async(issuer, sub, sid, now_ms))
    }

    fn begin_login(
        &mut self,
        name: &AttemptName,
        attempt: NewLoginAttempt,
        now_ms: u64,
    ) -> Result<(), IdentityError> {
        self.run(self.begin_login_async(name, attempt, now_ms))
    }

    fn take_login(&mut self, name: &AttemptName) -> Result<Option<LoginAttempt>, IdentityError> {
        self.run(self.take_login_async(name))
    }

    fn admit_token(
        &mut self,
        claim: &TokenClaim,
        ticket: &GrantTicket,
        now_ms: u64,
    ) -> Result<Admission, IdentityError> {
        self.run(self.admit_async(claim, ticket, now_ms))
    }

    fn grant(&self, id: &GrantId) -> Result<Option<Grant>, IdentityError> {
        self.run(self.grant_async(id))
    }

    fn grants_of(&self, person: &PersonId) -> Result<Vec<Grant>, IdentityError> {
        self.run(self.grants_of_async(person))
    }

    fn approve_grant(
        &mut self,
        person: &PersonId,
        id: &GrantId,
        cap: TierCap,
        now_ms: u64,
    ) -> Result<Grant, IdentityError> {
        self.run(self.approve_async(person, id, cap, now_ms))
    }

    fn deny_grant(
        &mut self,
        person: &PersonId,
        id: &GrantId,
        now_ms: u64,
    ) -> Result<Grant, IdentityError> {
        self.run(self.deny_async(person, id, now_ms))
    }

    fn revoke_grant(
        &mut self,
        person: &PersonId,
        id: &GrantId,
        now_ms: u64,
    ) -> Result<Grant, IdentityError> {
        self.run(self.revoke_async(person, id, now_ms))
    }

    fn allow_again(
        &mut self,
        person: &PersonId,
        id: &GrantId,
        cap: TierCap,
        ticket: &GrantTicket,
        now_ms: u64,
    ) -> Result<Grant, IdentityError> {
        self.run(self.allow_again_async(person, id, cap, ticket, now_ms))
    }

    fn due_revokes(&self, now_ms: u64, limit: usize) -> Result<Vec<RevokeJob>, IdentityError> {
        self.run(self.due_revokes_async(now_ms, limit))
    }

    fn record_revoke(
        &mut self,
        id: &GrantId,
        answer: RevokeAnswer,
        now_ms: u64,
    ) -> Result<Grant, IdentityError> {
        self.run(self.record_revoke_async(id, answer, now_ms))
    }

    fn retry_revoke(
        &mut self,
        person: &PersonId,
        id: &GrantId,
        now_ms: u64,
    ) -> Result<Grant, IdentityError> {
        self.run(self.retry_revoke_async(person, id, now_ms))
    }

    fn purge(&mut self, now_ms: u64, limits: &SessionLimits) -> Result<Purged, IdentityError> {
        self.run(self.purge_async(now_ms, limits))
    }
}
