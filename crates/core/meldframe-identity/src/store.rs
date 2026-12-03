//! The synchronous seam of identity and the refusals it answers with.

use meldframe_text::TextError;

use crate::{Membership, Person, PersonId, SignIn, Subject, Workspace, WorkspaceId};

/// What a sign-in came to.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SignedIn {
    /// The person, new or found.
    pub person: Person,
    /// The personal workspace of the person: the one the first sign-in made.
    pub workspace: WorkspaceId,
    /// Whether this call created the person and the workspace.
    pub created: bool,
}

/// Where people, workspaces, memberships and the allow-list live. Synchronous and `&mut self` for a write, like `Store`
/// of the host: an adapter over a shared backend keeps its own connection and enforces the same rules there (for a
/// database: unique `(issuer, subject)`, and one transaction for the three rows of a first sign-in). A backend that
/// cannot answer is [`IdentityError::Unavailable`]. Every adapter passes [`crate::contract`].
///
/// What the contract cannot test, an adapter over a shared backend must still do: when two first sign-ins of one new
/// subject race, the loser meets the unique `(issuer, subject)`, reads again and returns the person found with
/// `created: false` (never `IdTaken` or `Unavailable`); the cap of people is counted and the person inserted under one
/// lock; a time over `i64::MAX` is refused before it is stored. `Debug` of a sign-in, a person or a subject prints the
/// subject and the name: do not log them.
pub trait IdentityStore {
    /// Put a subject on the allow-list. Idempotent.
    fn allow_subject(&mut self, subject: &Subject) -> Result<(), IdentityError>;

    /// Whether a subject is on the allow-list.
    fn is_allowed(&self, subject: &Subject) -> Result<bool, IdentityError>;

    /// Sign a subject in. A person that exists is found (and refused if disabled); otherwise [`crate::admit`] decides
    /// with the policy of the call and, when the subject is admitted, the person, the personal workspace and the owner
    /// membership are created together or not at all. An id of the call that is already taken is
    /// [`IdentityError::IdTaken`] and nothing is written.
    fn sign_in(&mut self, claim: SignIn) -> Result<SignedIn, IdentityError>;

    /// A person by id.
    fn person(&self, id: &PersonId) -> Result<Option<Person>, IdentityError>;

    /// A person by the subject that signs in as them.
    fn person_by_subject(&self, subject: &Subject) -> Result<Option<Person>, IdentityError>;

    /// A workspace by id.
    fn workspace(&self, id: &WorkspaceId) -> Result<Option<Workspace>, IdentityError>;

    /// The memberships of a person, oldest first.
    fn memberships_of(&self, person: &PersonId) -> Result<Vec<Membership>, IdentityError>;

    /// Disable a person at `now_ms`: no new sign-in. A second call keeps the first time. An unknown person is
    /// [`IdentityError::UnknownPerson`]. Ending sessions and grants is not here.
    fn disable(&mut self, person: &PersonId, now_ms: u64) -> Result<(), IdentityError>;
}

/// A refusal of the identity seam. None of them carries a text to show a person; a hidden character of a subject is
/// named by its code, never printed.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum IdentityError {
    /// The issuer of a subject broke a text rule.
    BadIssuer(TextError),
    /// The subject of a subject broke a text rule.
    BadSubject(TextError),
    /// Sign-up is an allow-list and the subject is not on it.
    SignupClosed,
    /// Sign-up is open and the number of people is at its cap.
    PeopleFull,
    /// The person is disabled: no new sign-in.
    Disabled,
    /// No such person.
    UnknownPerson,
    /// A person or a workspace with one of the ids of a first sign-in exists already; the caller makes new ids.
    IdTaken,
    /// The backend cannot answer now (a database that is down). Retry; never read it as a refusal of the person.
    Unavailable,
}

impl std::fmt::Display for IdentityError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            IdentityError::BadIssuer(e) => write!(f, "the issuer {e}"),
            IdentityError::BadSubject(e) => write!(f, "the subject {e}"),
            IdentityError::SignupClosed => write!(f, "sign-up is closed for this subject"),
            IdentityError::PeopleFull => write!(f, "the number of people is at its cap"),
            IdentityError::Disabled => write!(f, "the person is disabled"),
            IdentityError::UnknownPerson => write!(f, "no such person"),
            IdentityError::IdTaken => write!(f, "an id of this sign-in is already taken"),
            IdentityError::Unavailable => write!(f, "the identity store is not available"),
        }
    }
}

impl std::error::Error for IdentityError {}
