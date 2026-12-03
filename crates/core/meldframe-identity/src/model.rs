//! The rows of identity (a person, a workspace and a membership) and the subject that ties a person to a provider.

use crate::{IdentityError, PersonId, WorkspaceId};

/// A person. The id is what actors and logs hold; the subject ties it to the identity provider; the display name is
/// made safe and capped where it enters (see [`crate::SignIn::new`]).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Person {
    /// The id of the person.
    pub id: PersonId,
    /// The issuer and the subject that signed this person in.
    pub subject: Subject,
    /// A name for a person to read, never empty.
    pub display_name: String,
    /// When the person was disabled, in milliseconds, or `None`. A disabled person cannot sign in.
    pub disabled_at_ms: Option<u64>,
}

impl Person {
    /// Whether the person was disabled.
    pub fn is_disabled(&self) -> bool {
        self.disabled_at_ms.is_some()
    }
}

/// A workspace: the tenant. Its owner is a person; who else belongs is in the memberships.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Workspace {
    /// The id of the workspace.
    pub id: WorkspaceId,
    /// A name that passes `meldframe_text::workspace_name`.
    pub name: String,
    /// The person that owns it.
    pub owner: PersonId,
}

/// What a person is to a workspace. In M2 a workspace has one person, its owner; a role for a member arrives with
/// invitations, so the enum is open.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[non_exhaustive]
pub enum Role {
    /// The person that made the workspace.
    Owner,
}

/// A person in a workspace with a role.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Membership {
    /// The workspace.
    pub workspace: WorkspaceId,
    /// The person.
    pub person: PersonId,
    /// The role of the person there.
    pub role: Role,
}

/// The longest subject, in bytes (ADR-0022: `sub` is 255 bytes).
pub const MAX_SUBJECT: usize = 255;
/// The longest issuer, in bytes. A working default: an issuer is a URL the server is configured with.
pub const MAX_ISSUER: usize = 512;

/// Who an identity provider says someone is: the issuer and its opaque subject. Two subjects are the same person only
/// when both parts are equal, so the same subject text at another issuer is another person. The email is not part of
/// it and is not kept.
#[derive(Debug, Clone, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct Subject {
    issuer: String,
    subject: String,
}

impl Subject {
    /// A subject, refused when a part is empty, over its bound in bytes or characters, or holds a control or hidden
    /// character (the strict rule of `meldframe_text::plain`). Nothing is cleaned: a subject is an identifier.
    pub fn new(issuer: &str, subject: &str) -> Result<Self, IdentityError> {
        meldframe_text::plain(issuer, MAX_ISSUER, MAX_ISSUER).map_err(IdentityError::BadIssuer)?;
        meldframe_text::plain(subject, MAX_SUBJECT, MAX_SUBJECT)
            .map_err(IdentityError::BadSubject)?;
        Ok(Self {
            issuer: issuer.to_owned(),
            subject: subject.to_owned(),
        })
    }

    /// The issuer.
    pub fn issuer(&self) -> &str {
        &self.issuer
    }

    /// The subject the issuer gave.
    pub fn subject(&self) -> &str {
        &self.subject
    }
}
