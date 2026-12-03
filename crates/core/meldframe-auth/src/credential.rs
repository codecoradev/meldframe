//! The credential a caller presents, whose text no formatter ever prints.

use std::fmt;

/// What a caller presented to prove who it is, borrowed from the request. Only the bearer token exists today; the
/// cookie of a signed-in person joins it in slice 4 (hence `non_exhaustive`: a caller outside this crate must keep
/// an arm for credentials it does not know, and an authenticator that does not know one refuses it).
///
/// The text is a secret: `Debug` shows the kind and never the text, there is no `Display` and no `PartialEq` (so a
/// comparison of two secrets is written where it is meant, in constant time).
#[derive(Clone, Copy)]
#[non_exhaustive]
pub enum Credential<'a> {
    /// The token of an `Authorization: Bearer <token>` header.
    Bearer(&'a str),
}

impl<'a> Credential<'a> {
    /// A bearer token, as the request carried it.
    pub fn bearer(token: &'a str) -> Self {
        Credential::Bearer(token)
    }

    /// The token, when this is a bearer credential.
    pub fn as_bearer(&self) -> Option<&'a str> {
        match self {
            Credential::Bearer(token) => Some(token),
        }
    }
}

impl fmt::Debug for Credential<'_> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Credential::Bearer(_) => f.write_str("Bearer(<redacted>)"),
        }
    }
}
