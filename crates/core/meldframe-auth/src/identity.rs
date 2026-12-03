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

/// Why a credential gave no identity. The two are never mixed: a wrong credential is the caller's to fix, an
/// unreachable provider is retryable and must not make a client discard a good credential (ADR-0022).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum AuthError {
    /// The credential is unknown, expired or revoked; or it is of a kind this authenticator does not take.
    Unauthenticated,
    /// The answer cannot be had now (a key set or a database is out of reach). The text is for the log, never for
    /// the caller, and never holds the credential; `meldframe-http` writes it to the server's standard error.
    Unavailable(String),
}

impl fmt::Display for AuthError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            AuthError::Unauthenticated => f.write_str("the credential is not valid"),
            AuthError::Unavailable(why) => write!(f, "identity is unavailable: {why}"),
        }
    }
}

impl std::error::Error for AuthError {}
