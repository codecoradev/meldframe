//! The identity an authenticator answers with, and why it may answer with none.

use meldframe_principal::Principal;
use std::fmt;

/// Who the credential belongs to. Today it holds the [`Principal`] and nothing else; the session and the expiry of
/// the credential join it when revocation reaches open sockets (slice 3b), so it has a constructor and no public
/// field. Whoever builds one decides the principal's kind by the kind of credential it verified: this crate
/// builds only agents.
#[derive(Debug, Clone, PartialEq, Eq)]
#[non_exhaustive]
pub struct Identity {
    principal: Principal,
}

impl Identity {
    /// An identity for `principal`.
    pub fn new(principal: Principal) -> Self {
        Identity { principal }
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
