//! The in-memory adapter of `IdentityStore`.

use std::collections::{BTreeMap, BTreeSet};

use crate::{
    IdentityError, IdentityStore, Membership, Person, PersonId, SignIn, SignedIn, Subject,
    Workspace, WorkspaceId, admit,
};

/// Identity kept in memory: for tests and for a server with no database. Every write checks first and then inserts,
/// so a refused call leaves no row.
#[derive(Debug, Default)]
pub struct MemoryIdentity {
    allowed: BTreeSet<Subject>,
    people: BTreeMap<PersonId, Person>,
    by_subject: BTreeMap<Subject, PersonId>,
    workspaces: BTreeMap<WorkspaceId, Workspace>,
    memberships: Vec<Membership>,
}

impl MemoryIdentity {
    /// An empty store: nobody is allowed and nobody exists.
    pub fn new() -> Self {
        Self::default()
    }

    /// The workspace a person made at the first sign-in: their first membership.
    fn personal(&self, person: &PersonId) -> Option<WorkspaceId> {
        self.memberships
            .iter()
            .find(|m| &m.person == person)
            .map(|m| m.workspace.clone())
    }
}

impl IdentityStore for MemoryIdentity {
    fn allow_subject(&mut self, subject: &Subject) -> Result<(), IdentityError> {
        self.allowed.insert(subject.clone());
        Ok(())
    }

    fn is_allowed(&self, subject: &Subject) -> Result<bool, IdentityError> {
        Ok(self.allowed.contains(subject))
    }

    fn sign_in(&mut self, claim: SignIn) -> Result<SignedIn, IdentityError> {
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

    fn disable(&mut self, person: &PersonId, now_ms: u64) -> Result<(), IdentityError> {
        let person = self
            .people
            .get_mut(person)
            .ok_or(IdentityError::UnknownPerson)?;
        person.disabled_at_ms.get_or_insert(now_ms);
        Ok(())
    }
}
