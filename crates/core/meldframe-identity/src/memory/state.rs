//! The rows the memory adapter keeps, and how a person signs in and is disabled.

use std::collections::{BTreeMap, BTreeSet};

use crate::store::check_time;
use crate::{
    AttemptName, DisabledPerson, Grant, IdentityError, LoginAttempt, Membership, Person, PersonId,
    Session, SessionName, SignIn, SignedIn, Subject, Workspace, WorkspaceId, admit,
};

/// A session and the order it was inserted in, which tells two that began in the same millisecond apart.
#[derive(Debug)]
pub(super) struct SessionRow {
    pub(super) seq: u64,
    pub(super) session: Session,
}

/// Identity kept in memory: for tests and for a server with no database. Every write checks first and then inserts,
/// so a refused call leaves no row. A janitor (`purge`) must run now and then, as it does on a database: an attempt
/// that expired and a session that ended stay until it does.
#[derive(Debug, Default)]
pub struct MemoryIdentity {
    pub(super) allowed: BTreeSet<Subject>,
    pub(super) people: BTreeMap<PersonId, Person>,
    pub(super) by_subject: BTreeMap<Subject, PersonId>,
    pub(super) workspaces: BTreeMap<WorkspaceId, Workspace>,
    pub(super) memberships: Vec<Membership>,
    pub(super) sessions: BTreeMap<SessionName, SessionRow>,
    pub(super) next_seq: u64,
    pub(super) attempts: BTreeMap<AttemptName, LoginAttempt>,
    /// Every grant, in the order it was made: the rows of a pair are read oldest first.
    pub(super) grants: Vec<Grant>,
}

impl MemoryIdentity {
    /// An empty store: nobody is allowed and nobody exists.
    pub fn new() -> Self {
        Self::default()
    }

    /// The workspace a person made at the first sign-in: their first membership.
    pub(super) fn personal(&self, person: &PersonId) -> Option<WorkspaceId> {
        self.memberships
            .iter()
            .find(|m| &m.person == person)
            .map(|m| m.workspace.clone())
    }

    pub(super) fn sign_in_impl(&mut self, claim: SignIn) -> Result<SignedIn, IdentityError> {
        if let Some(person) = self
            .by_subject
            .get(claim.subject())
            .and_then(|id| self.people.get(id))
        {
            if person.is_disabled() {
                return Err(IdentityError::Disabled);
            }
            let workspace = self
                .personal(&person.id)
                .ok_or(IdentityError::Unavailable)?;
            return Ok(SignedIn {
                person: person.clone(),
                workspace,
                created: false,
            });
        }
        admit(
            claim.policy(),
            self.allowed.contains(claim.subject()),
            self.people.len(),
        )?;
        if self.people.contains_key(&claim.ids().person)
            || self.workspaces.contains_key(&claim.ids().workspace)
        {
            return Err(IdentityError::IdTaken);
        }
        let (person, workspace, membership) = claim.into_rows();
        let signed = SignedIn {
            person: person.clone(),
            workspace: workspace.id.clone(),
            created: true,
        };
        self.by_subject
            .insert(person.subject.clone(), person.id.clone());
        self.people.insert(person.id.clone(), person);
        self.workspaces.insert(workspace.id.clone(), workspace);
        self.memberships.push(membership);
        Ok(signed)
    }

    pub(super) fn disable_impl(
        &mut self,
        person: &PersonId,
        now_ms: u64,
    ) -> Result<DisabledPerson, IdentityError> {
        check_time(now_ms)?;
        let row = self
            .people
            .get_mut(person)
            .ok_or(IdentityError::UnknownPerson)?;
        row.disabled_at_ms.get_or_insert(now_ms);
        Ok(DisabledPerson {
            sessions: self.end_all_of(person, now_ms, crate::EndReason::PersonDisabled),
            grants: self.revoke_all_of(person, now_ms),
        })
    }
}
