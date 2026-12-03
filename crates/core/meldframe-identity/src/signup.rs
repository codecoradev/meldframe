//! The rules of a first sign-in: who is admitted, the display name, and the rows that are created.

use crate::{IdentityError, Membership, NewIds, Person, PersonId, Role, Subject, Workspace};
use meldframe_text::label;

/// The longest display name, in characters (ADR-0022).
pub const MAX_DISPLAY_NAME: usize = 128;
/// The cap of people when sign-up is open and the owner set none (`MELDFRAME_MAX_PEOPLE`, ADR-0022).
pub const DEFAULT_MAX_PEOPLE: usize = 50;
/// The name of a personal workspace; its owner can rename it later.
pub const PERSONAL_WORKSPACE_NAME: &str = "Personal workspace";

/// Who may sign up. A person who exists is not asked again: this decides the creation of a person only.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SignupPolicy {
    /// Only subjects on the allow-list (the default; an empty list admits nobody).
    Allowlist,
    /// Anyone the provider admits, while the number of people is under `max_people`.
    Open {
        /// The most people that may exist; a person who exists still signs in at the cap.
        max_people: usize,
    },
}

/// Whether a subject that is not a person yet may become one: `listed` says it is on the allow-list and `people` is
/// how many people exist (disabled ones too). The one rule every adapter calls.
pub fn admit(policy: SignupPolicy, listed: bool, people: usize) -> Result<(), IdentityError> {
    match policy {
        SignupPolicy::Allowlist if listed => Ok(()),
        SignupPolicy::Allowlist => Err(IdentityError::SignupClosed),
        SignupPolicy::Open { max_people } if people < max_people => Ok(()),
        SignupPolicy::Open { .. } => Err(IdentityError::PeopleFull),
    }
}

/// The name claim as a person reads it: the display profile of `meldframe_text::label` capped at
/// [`MAX_DISPLAY_NAME`], and when nothing is left, the word Person and four characters of the id.
fn display_name(raw: &str, id: &PersonId) -> String {
    let name = label(raw, MAX_DISPLAY_NAME);
    if name.is_empty() {
        format!("Person {}", id.short())
    } else {
        name
    }
}

/// One sign-in of a subject: what the adapter needs to find the person or to create it. The name is made safe when
/// the value is built, so no adapter can store a raw one.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SignIn {
    subject: Subject,
    name: String,
    ids: NewIds,
    policy: SignupPolicy,
}

impl SignIn {
    /// A sign-in of `subject` with the name claim `raw_name` (an empty or missing claim is `""`), the ids to use if the
    /// person is new, and the sign-up policy. The ids are unused when the subject is already a person.
    pub fn new(subject: Subject, raw_name: &str, ids: NewIds, policy: SignupPolicy) -> Self {
        let name = display_name(raw_name, &ids.person);
        Self {
            subject,
            name,
            ids,
            policy,
        }
    }

    /// The subject that signs in.
    pub fn subject(&self) -> &Subject {
        &self.subject
    }

    /// The sign-up policy of this call.
    pub fn policy(&self) -> SignupPolicy {
        self.policy
    }

    /// The ids a new person and workspace would take.
    pub fn ids(&self) -> &NewIds {
        &self.ids
    }

    /// The three rows a first sign-in writes together: the person, the personal workspace the person owns, and the
    /// owner membership. An adapter writes all three or none.
    pub fn into_rows(self) -> (Person, Workspace, Membership) {
        let NewIds { person, workspace } = self.ids;
        let membership = Membership {
            workspace: workspace.clone(),
            person: person.clone(),
            role: Role::Owner,
        };
        let workspace = Workspace {
            id: workspace,
            name: PERSONAL_WORKSPACE_NAME.to_owned(),
            owner: person.clone(),
        };
        let person = Person {
            id: person,
            subject: self.subject,
            display_name: self.name,
            disabled_at_ms: None,
        };
        (person, workspace, membership)
    }
}
