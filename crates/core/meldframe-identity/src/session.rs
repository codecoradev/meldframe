//! Sign-in sessions as the store keeps them: the secret of a cookie, the name the store holds instead of it, the row, how
//! one ends and the bounds of a person's sessions (ADR-0022).
//!
//! The cookie value is 32 bytes of entropy the caller drew, written as base64url; the store never sees it, only its
//! SHA-256, the [`SessionName`], so a leaked table gives no cookie. A session lives under [`SessionLimits`] of the
//! authentication crate (8 hours idle and 24 hours absolute by default, both reached at `>=`) and a person has at most
//! [`MAX_SESSIONS_PER_PERSON`] live ones: the oldest ends when an eleventh begins.

use meldframe_auth::{SessionLimits, SessionRecord, SessionRef};

use crate::digest::{digest_type, secret_type};
use crate::{BadId, IdentityError, PersonId, WorkspaceId};

/// The most live sessions a person has; an eleventh ends the oldest (ADR-0022).
pub const MAX_SESSIONS_PER_PERSON: usize = 10;
/// The longest identity-provider session id (`sid`) a session keeps, in bytes (ADR-0022: 255, as the logout token's).
pub const MAX_SID: usize = 255;

digest_type!(
    /// The name of a session: the SHA-256 of its cookie value, and the key of its row. `Debug` shows nothing of it.
    SessionName,
    false
);

secret_type!(
    /// The value of a session cookie, made from bytes the caller drew from a secure source. It is shown to the browser
    /// once, in `Set-Cookie`, and never stored: the store keeps [`SessionSecret::name`]. `Debug` shows nothing of it.
    SessionSecret,
    SessionName
);

impl SessionName {
    /// The reference the authentication crate binds sockets and its index to. It is the same text, so a lookup that
    /// gets a [`SessionRef`] back finds the row by it.
    pub fn session_ref(&self) -> SessionRef {
        SessionRef::new(self.as_str())
    }

    /// The name a reference carries, refused unless it has the shape this crate writes (a reference made by another
    /// lookup is not a session of this store).
    pub fn from_ref(session: &SessionRef) -> Result<Self, BadId> {
        Self::parse(session.as_str())
    }
}

/// Why a session ended. The row stays until the janitor removes it, so the reason can be read.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum EndReason {
    /// The person signed out of this session.
    SignedOut,
    /// The person signed out of every session ("sign out everywhere").
    SignedOutEverywhere,
    /// The identity provider's back-channel logout named it.
    BackChannel,
    /// An eleventh session began and this was the oldest.
    Evicted,
    /// The person was disabled.
    PersonDisabled,
}

impl EndReason {
    /// Every reason, in the order of the enum.
    pub const ALL: [EndReason; 5] = [
        EndReason::SignedOut,
        EndReason::SignedOutEverywhere,
        EndReason::BackChannel,
        EndReason::Evicted,
        EndReason::PersonDisabled,
    ];

    /// The stable lower-case word of the reason, as a store writes it.
    pub fn as_str(self) -> &'static str {
        match self {
            EndReason::SignedOut => "signed_out",
            EndReason::SignedOutEverywhere => "signed_out_everywhere",
            EndReason::BackChannel => "back_channel",
            EndReason::Evicted => "evicted",
            EndReason::PersonDisabled => "person_disabled",
        }
    }
}

/// When and why a session was ended.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Ended {
    /// The time it ended, in milliseconds.
    pub at_ms: u64,
    /// Why.
    pub reason: EndReason,
}

/// A sign-in session: whose it is, in which workspace, and when it began and was last used (milliseconds since the
/// Unix epoch).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Session {
    /// The key of the row.
    pub name: SessionName,
    /// The person. The actor of the session is `person:<id>`.
    pub person: PersonId,
    /// The workspace of the session: the principal's workspace comes only from here (ADR-0006).
    pub workspace: WorkspaceId,
    /// The session id (`sid`) of the identity provider, which a back-channel logout names; `None` when its ID token
    /// carried none.
    pub idp_sid: Option<String>,
    /// When it began.
    pub created_ms: u64,
    /// When it was last used, never before `created_ms`.
    pub last_seen_ms: u64,
    /// When and why it ended, or `None` while it has not.
    pub ended: Option<Ended>,
}

impl Session {
    /// Whether the session is alive at `now`: it has not ended and is inside `limits` (the rule of the authenticator,
    /// [`SessionLimits::live`]).
    pub fn is_live(&self, now: u64, limits: &SessionLimits) -> bool {
        self.ended.is_none() && limits.live(now, self.created_ms, self.last_seen_ms)
    }

    /// Whether the session holds one of its person's [`MAX_SESSIONS_PER_PERSON`] slots at `now`: it has not ended and
    /// has not run out of time under `limits`. Unlike [`Session::is_live`] it does not ask whether a time is further
    /// ahead of the clock than the leeway: a session that began ahead of the store's clock (the clock went back) is
    /// not found by a lookup until the clock catches up, but it still holds its slot, so that a clock that steps back
    /// and forward again cannot bring a person over ten. The one reading that every adapter counts by.
    pub fn holds_slot(&self, now: u64, limits: &SessionLimits) -> bool {
        self.ended.is_none()
            && now.saturating_sub(self.created_ms) < limits.absolute_ms
            && now.saturating_sub(self.last_seen_ms) < limits.idle_ms
    }

    /// What the authenticator needs of the session: the workspace, the actor of the person and the two times.
    pub fn record(&self) -> SessionRecord {
        SessionRecord::new(
            self.workspace.as_str(),
            self.person.actor(),
            self.created_ms,
            self.last_seen_ms,
        )
    }
}

/// What a store needs to begin a session: the name of its cookie, the person and the workspace, and the identity
/// provider's session id. The cookie value itself never gets here.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NewSession {
    /// The name of the cookie: [`SessionSecret::name`].
    pub name: SessionName,
    /// The person who signed in.
    pub person: PersonId,
    /// The workspace the session is in: one the person is a member of.
    pub workspace: WorkspaceId,
    idp_sid: Option<String>,
}

impl NewSession {
    /// A session of `person` in `workspace`. `idp_sid` is the `sid` of the ID token when it had one: it is an
    /// identifier, so it is refused (never cleaned) when it is empty, over [`MAX_SID`] bytes or holds a control or
    /// hidden character.
    pub fn new(
        name: SessionName,
        person: PersonId,
        workspace: WorkspaceId,
        idp_sid: Option<&str>,
    ) -> Result<Self, IdentityError> {
        if let Some(sid) = idp_sid {
            meldframe_text::plain(sid, MAX_SID, MAX_SID).map_err(IdentityError::BadSessionId)?;
        }
        Ok(Self {
            name,
            person,
            workspace,
            idp_sid: idp_sid.map(str::to_owned),
        })
    }

    /// The identity provider's session id, if any.
    pub fn idp_sid(&self) -> Option<&str> {
        self.idp_sid.as_deref()
    }
}

/// A session that began, and the live sessions of the same person that ended to make room (the oldest, when this was
/// the eleventh). The caller tells the authenticator about each one: `SessionAuthenticator::revoke`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Started {
    /// The new session.
    pub session: Session,
    /// The sessions ended to make room, oldest first.
    pub evicted: Vec<SessionName>,
}
