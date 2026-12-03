//! The credential a caller presents, whose text no formatter ever prints.

use std::fmt;

/// What a caller presented to prove who it is, borrowed from the request: the bearer token of an agent, or the
/// session cookie of a person (`non_exhaustive`: a caller outside this crate must keep an arm for credentials it
/// does not know, and an authenticator that does not know one refuses it, as [`crate::DevTokens`] does the cookie).
///
/// The text is a secret: `Debug` shows the kind and never the text, there is no `Display` and no `PartialEq` (so a
/// comparison of two secrets is written where it is meant, in constant time).
#[derive(Clone, Copy)]
#[non_exhaustive]
pub enum Credential<'a> {
    /// The token of an `Authorization: Bearer <token>` header.
    Bearer(&'a str),
    /// The value of the session cookie ([`crate::SESSION_COOKIE`]) of a request. The HTTP crate makes one only
    /// after the header passed [`crate::cookie_value`] and, where the request is held to it, [`crate::origin_ok`],
    /// so an authenticator judges the id and nothing of the request.
    Cookie(&'a str),
}

impl<'a> Credential<'a> {
    /// A bearer token, as the request carried it.
    pub fn bearer(token: &'a str) -> Self {
        Credential::Bearer(token)
    }

    /// A session cookie value, as the request carried it.
    pub fn cookie(value: &'a str) -> Self {
        Credential::Cookie(value)
    }

    /// The token, when this is a bearer credential.
    pub fn as_bearer(&self) -> Option<&'a str> {
        match self {
            Credential::Bearer(token) => Some(token),
            Credential::Cookie(_) => None,
        }
    }

    /// The value of the session cookie, when this is a cookie credential.
    pub fn as_cookie(&self) -> Option<&'a str> {
        match self {
            Credential::Cookie(value) => Some(value),
            Credential::Bearer(_) => None,
        }
    }
}

impl fmt::Debug for Credential<'_> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Credential::Bearer(_) => f.write_str("Bearer(<redacted>)"),
            Credential::Cookie(_) => f.write_str("Cookie(<redacted>)"),
        }
    }
}
