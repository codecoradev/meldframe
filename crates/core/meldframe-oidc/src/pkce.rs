//! PKCE (RFC 7636): the code verifier, and the S256 challenge that goes in the authorization URL.
//!
//! The method is `S256` and nothing else is built: there is no `plain`, so no code path can send the verifier itself in
//! the URL. A verifier is 43 to 128 characters of the unreserved set (`A-Z a-z 0-9 - . _ ~`), checked on the way in
//! from a store as well as on the way out of the random bytes the caller hands over.

use crate::code::text_of_code;
use base64::Engine as _;
use base64::engine::general_purpose::URL_SAFE_NO_PAD as B64;
use sha2::{Digest, Sha256};
use std::fmt;

/// The one challenge method: the value of `code_challenge_method`.
pub const PKCE_METHOD: &str = "S256";
const MIN: usize = 43;
const MAX: usize = 128;

/// A PKCE code verifier: a secret that stays on the server and goes to the token endpoint, never in a URL.
///
/// There is no `Clone`, no `PartialEq` and no `Display`, and `Debug` says nothing of the text.
pub struct Verifier(String);

impl Verifier {
    /// A verifier from 32 bytes the caller drew from a secure source: 43 characters of base64url, 256 bits.
    pub fn from_bytes(bytes: &[u8; 32]) -> Self {
        Verifier(B64.encode(bytes))
    }

    /// A verifier read back from a store, or sent by a peer: 43 to 128 characters of the unreserved set.
    pub fn parse(text: &str) -> Result<Self, PkceError> {
        if text.len() < MIN {
            return Err(PkceError::TooShort);
        }
        if text.len() > MAX {
            return Err(PkceError::TooLong);
        }
        let unreserved =
            |b: u8| b.is_ascii_alphanumeric() || matches!(b, b'-' | b'.' | b'_' | b'~');
        if !text.bytes().all(unreserved) {
            return Err(PkceError::BadCharacter);
        }
        Ok(Verifier(text.to_owned()))
    }

    /// The text, for the token request and for a store; the caller must not log it.
    pub fn expose(&self) -> &str {
        &self.0
    }

    /// The S256 challenge: the base64url of the SHA-256 of the verifier's ASCII, with no padding.
    pub fn challenge(&self) -> String {
        B64.encode(Sha256::digest(self.0.as_bytes()))
    }
}

impl fmt::Debug for Verifier {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("Verifier(<redacted>)")
    }
}

/// Why a text is not a code verifier.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PkceError {
    /// Under 43 characters.
    TooShort,
    /// Over 128 characters.
    TooLong,
    /// A character outside `A-Z a-z 0-9 - . _ ~`.
    BadCharacter,
}

impl PkceError {
    /// A stable code for a log line; the same text as `Display`.
    pub fn code(&self) -> &'static str {
        match self {
            PkceError::TooShort => "pkce_verifier_too_short",
            PkceError::TooLong => "pkce_verifier_too_long",
            PkceError::BadCharacter => "pkce_verifier_bad_character",
        }
    }
}

text_of_code!(PkceError);
