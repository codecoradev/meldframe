//! The `WWW-Authenticate` challenge of an agent endpoint (ADR-0022, RFC 6750 and RFC 9728).
//!
//! Three shapes, each with `resource_metadata` (the address of the metadata document, which is how an MCP client finds
//! the authorization server) and nothing the caller wrote:
//!
//! - [`Challenge::Missing`]: no credential. `Bearer resource_metadata="..."`, with no `error` (RFC 6750 section 3.1).
//! - [`Challenge::InvalidToken`]: a token that was refused. `error="invalid_token"` and a fixed description.
//! - [`Challenge::InsufficientScope`]: a token that does not reach the tier a call needs. `error="insufficient_scope"`,
//!   a fixed description and the tier words that call needs.
//!
//! A `scope` parameter is written only with [`TierMode::Required`] and only for a set of tiers that is not empty. With
//! [`TierMode::Off`] **no `scope` is ever written**, whatever tiers the caller passes: the metadata does not advertise
//! the tier words then, and Gatehouse refuses an authorization request for a scope it does not serve (`invalid_scope`),
//! which would break every connection. The `scope` is **a request a client can follow as it is**: `offline_access` (the
//! metadata advertises it, and without it a client gets a one-hour token and no refresh) and then the tier words. A
//! client prefers the `scope` of a challenge to `scopes_supported`, so a challenge that named only tiers would leave the
//! refresh out. The tiers are the ones the caller names **and Read**, because with the tier words required a token
//! without `meldframe:read` is refused `invalid_token`: a client that asked for exactly the missing tier would get a
//! token that is then refused (a step-up loop). With the tier words off no `scope` is written, so a client falls back to
//! `scopes_supported`, which is `offline_access`; and an `insufficient_scope` with the tier words off is an error
//! ([`ChallengeError::TiersOff`]), not a challenge: there is no tier word a client could ask for, so the caller answers
//! a plain 403 (a client sent round with no remedy it can follow would only be sent round again).
//!
//! A client that re-authorizes with exactly the words of the challenge gets exactly those tiers. So for
//! `insufficient_scope` the caller passes **the tiers the token already holds together with the one the call needs**
//! (the first from [`crate::AccessToken::claimed_tiers`] or from the grant's cap); passing only the missing one would
//! take the tiers the client held away from the new token. Reading the claimed tiers for the words of a challenge is
//! allowed and is not an authorization decision: the cap and the policy decide what a call reaches, as before. Every
//! value is written by
//! [`quoted`]; every value that is not a fixed word or a tier word comes from a
//! [`Resource`], which cannot hold a quote, a backslash, a break or a space, and `error` and `error_description` are
//! constants of this module: no text of a request, a token or an error reaches the header. (`error_description` says
//! "tier" and not "scope", as the glossary asks, and holds only what RFC 6750 allows in one.)

use crate::access::TierMode;
use crate::code::text_of_code;
use crate::metadata::OFFLINE_ACCESS;
use crate::resource::Resource;
use crate::scope::TierSet;

/// The description of `invalid_token`. Fixed.
pub const INVALID_TOKEN_DESCRIPTION: &str = "The access token is not valid.";
/// The description of `insufficient_scope`. Fixed.
pub const INSUFFICIENT_SCOPE_DESCRIPTION: &str =
    "The access token does not reach the tier this call needs.";

/// What the server answers a call that has no usable credential.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Challenge {
    /// No credential was sent. `scope` is the tiers the client should ask for (never written with the tier words off).
    Missing { scope: TierSet },
    /// The token was refused (a bad signature, an expired one, the wrong audience). `scope` as above.
    InvalidToken { scope: TierSet },
    /// The token is good and reaches too little. `needed` is the tiers the client should ask for: those the call needs
    /// together with those the token already holds (so the new token loses nothing). It must not be empty, and the
    /// challenge is an error with the tier words off. Read is added to it.
    InsufficientScope { needed: TierSet },
}

impl Challenge {
    /// The value of the `WWW-Authenticate` header for `resource`: `Bearer` and its parameters, in the order `error`,
    /// `error_description`, `resource_metadata`, `scope`, separated by a comma and a space. With [`TierMode::Off`] no
    /// `scope` is written and `InsufficientScope` is [`ChallengeError::TiersOff`].
    pub fn header(&self, resource: &Resource, mode: TierMode) -> Result<String, ChallengeError> {
        let (error, tiers) = match *self {
            Challenge::Missing { scope } => (None, scope),
            Challenge::InvalidToken { scope } => {
                (Some(("invalid_token", INVALID_TOKEN_DESCRIPTION)), scope)
            }
            Challenge::InsufficientScope { .. } if mode == TierMode::Off => {
                return Err(ChallengeError::TiersOff);
            }
            Challenge::InsufficientScope { needed } if needed.is_empty() => {
                return Err(ChallengeError::NoTierNamed);
            }
            Challenge::InsufficientScope { needed } => (
                Some(("insufficient_scope", INSUFFICIENT_SCOPE_DESCRIPTION)),
                needed,
            ),
        };
        // With the tier words off none is written. Otherwise Read comes with every tier that is asked for: a token must
        // carry it when the tier words are required.
        let tiers = match (mode, tiers.is_empty()) {
            (TierMode::Off, _) | (_, true) => TierSet::none(),
            _ => TierSet::new(true, tiers.change(), tiers.delete()),
        };
        let mut params: Vec<(&str, String)> = Vec::new();
        if let Some((code, description)) = error {
            params.push(("error", code.to_owned()));
            params.push(("error_description", description.to_owned()));
        }
        params.push(("resource_metadata", resource.metadata_url()));
        if !tiers.is_empty() {
            let words = std::iter::once(OFFLINE_ACCESS).chain(tiers.words());
            params.push(("scope", words.collect::<Vec<_>>().join(" ")));
        }
        let mut header = String::from("Bearer ");
        for (i, (name, value)) in params.iter().enumerate() {
            let value = quoted(value).ok_or(ChallengeError::Unquotable)?;
            if i > 0 {
                header.push_str(", ");
            }
            header.push_str(&format!("{name}={value}"));
        }
        Ok(header)
    }
}

/// A header parameter value as an RFC 9110 quoted-string: the quote and the backslash escaped by a backslash, and
/// `None` for anything but space and visible ASCII (a control character, a line break, a tab, a byte of a non-ASCII
/// character), so no value can end the header, start another or smuggle a character a proxy reads differently.
pub fn quoted(value: &str) -> Option<String> {
    let mut out = String::with_capacity(value.len() + 2);
    out.push('"');
    for b in value.bytes() {
        match b {
            b'"' | b'\\' => {
                out.push('\\');
                out.push(b as char);
            }
            0x20..=0x7e => out.push(b as char),
            _ => return None,
        }
    }
    out.push('"');
    Some(out)
}

/// Why no challenge is made.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ChallengeError {
    /// `InsufficientScope` with no tier named.
    NoTierNamed,
    /// `InsufficientScope` with the tier words off: no tier word is advertised, so there is nothing to ask for.
    TiersOff,
    /// A value that cannot be quoted: not reachable from a [`Resource`] and the fixed words, and kept so that the one
    /// writer of a value refuses what it cannot write.
    Unquotable,
}

impl ChallengeError {
    /// A stable code for a log line; the same text as `Display`.
    pub fn code(&self) -> &'static str {
        match self {
            ChallengeError::NoTierNamed => "challenge_tier_missing",
            ChallengeError::TiersOff => "challenge_tiers_off",
            ChallengeError::Unquotable => "challenge_value_unquotable",
        }
    }
}

text_of_code!(ChallengeError);
