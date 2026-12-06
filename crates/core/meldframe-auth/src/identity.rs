//! The identity an authenticator answers with, and why it may answer with none.

use crate::SessionRef;
use meldframe_principal::Principal;
use std::fmt;

/// Who the credential belongs to: the [`Principal`], the sign-in session it came from (a cookie's, so a socket can
/// ask whether the session is still current) and the time a bearer token expires (so a socket ends with it); so it
/// has constructors and no public field. Whoever builds one decides the principal's kind by the kind of credential it
/// verified: this crate makes a person only in [`crate::SessionAuthenticator`], and everything else is an agent.
#[derive(Debug, Clone, PartialEq, Eq)]
#[non_exhaustive]
pub struct Identity {
    principal: Principal,
    session: Option<SessionRef>,
    expires_at_ms: Option<u64>,
}

impl Identity {
    /// An identity for `principal`.
    pub fn new(principal: Principal) -> Self {
        Identity {
            principal,
            session: None,
            expires_at_ms: None,
        }
    }

    /// The same identity, from the sign-in session `session`: a socket opened with it is bound to the session and
    /// ends with it. An authenticator that makes one answers [`crate::Authenticator::is_current`] for it; the
    /// default answer is no.
    pub fn with_session(mut self, session: SessionRef) -> Self {
        self.session = Some(session);
        self
    }

    /// The same identity, whose credential expires at `at_ms` (milliseconds since the Unix epoch, on the wall clock
    /// of the server): a socket opened with it ends then, whatever else is true of it.
    pub fn with_expiry(mut self, at_ms: u64) -> Self {
        self.expires_at_ms = Some(at_ms);
        self
    }

    /// The sign-in session of the credential, when it is a cookie.
    pub fn session(&self) -> Option<&SessionRef> {
        self.session.as_ref()
    }

    /// When the credential expires, if it does (a bearer token's `exp`).
    pub fn expires_at_ms(&self) -> Option<u64> {
        self.expires_at_ms
    }

    /// The principal behind the credential.
    pub fn principal(&self) -> &Principal {
        &self.principal
    }

    /// The principal, by value.
    pub fn into_principal(self) -> Principal {
        self.principal
    }
}

impl From<Principal> for Identity {
    fn from(principal: Principal) -> Self {
        Identity::new(principal)
    }
}

/// Why a credential that is good is refused anyway: the agent behind it has no standing grant (ADR-0022). The four words
/// are the codes of the refusal that reaches the caller, here so that every authenticator names them one way; none of
/// them says anything of the token, the person or the client.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Denial {
    /// The first call of a client for a person: the grant waits for the person to approve it.
    GrantPending,
    /// The grant was denied or revoked, or a bound holds this token back: the person allows the client again.
    GrantRevoked,
    /// The token's subject has not signed in to Meldframe, so there is nobody for an agent to act for.
    GrantRequiresSignIn,
    /// The person or the workspace holds the most grants it may.
    GrantLimit,
}

impl Denial {
    /// The stable code of the refusal, the one `docs/error-codes.md` lists.
    pub fn code(self) -> &'static str {
        match self {
            Denial::GrantPending => "grant_pending",
            Denial::GrantRevoked => "grant_revoked",
            Denial::GrantRequiresSignIn => "grant_requires_sign_in",
            Denial::GrantLimit => "grant_limit",
        }
    }
}

/// Why a credential gave no identity. The kinds are never mixed: a wrong credential is the caller's to fix, a good one
/// that is not let in is the person's to decide, and an unreachable provider is retryable and must not make a client
/// discard a good credential (ADR-0022).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum AuthError {
    /// The credential is unknown, expired or revoked; or it is of a kind this authenticator does not take.
    Unauthenticated,
    /// The credential is valid and the agent behind it is not let in: no grant, or one that is waiting, denied or over a
    /// cap. A 403 and never a 401, so a client does not send the person through authorization again (ADR-0022).
    Denied(Denial),
    /// The answer cannot be had now (a key set or a database is out of reach). The text is for the log, never for
    /// the caller, and never holds the credential; `meldframe-http` writes it to the server's standard error.
    Unavailable(String),
}

impl fmt::Display for AuthError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            AuthError::Unauthenticated => f.write_str("the credential is not valid"),
            AuthError::Denied(d) => write!(f, "the credential is refused: {}", d.code()),
            AuthError::Unavailable(why) => write!(f, "identity is unavailable: {why}"),
        }
    }
}

impl std::error::Error for AuthError {}
