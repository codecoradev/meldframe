//! The order of the checks, which is part of the contract: the size, the shape, the header, the key and the signature.
//! The payload is not read at all here; the claim checks come after, in the next slice, so that a claim of a token whose
//! signature is not good is never read and an unsigned token teaches a caller nothing about its claims.

use crate::header;
use crate::jwks::{Jwks, Lookup};
use base64::Engine as _;
use base64::engine::general_purpose::URL_SAFE_NO_PAD as B64;
use std::fmt;

/// The most bytes of an access token (ADR-0022).
pub const MAX_ACCESS_TOKEN: usize = 4096;
/// The most bytes of an ID token or a logout token, and the most any caller may ask for.
pub const MAX_ID_TOKEN: usize = 8192;
const ACCESS_TYP: &[&str] = &["at+jwt", "JWT"];

/// What the caller accepts of the token itself: its size and the `typ` of its header.
///
/// A header with no `typ`, and one with `JWT`, is accepted whatever the caller asks for, so a token of one kind (an ID
/// token, a logout token) is told from another by the claim checks (`aud`, `events`, `nonce`) of 5a-2 and slice 6, not
/// by `typ` alone.
#[derive(Debug, Clone)]
pub struct Accept<'a> {
    typ: &'a [&'a str],
    max_len: usize,
}

impl<'a> Accept<'a> {
    /// An access token: `typ` absent, `at+jwt` or `JWT`, at most [`MAX_ACCESS_TOKEN`] bytes.
    pub fn access_token() -> Self {
        Accept {
            typ: ACCESS_TYP,
            max_len: MAX_ACCESS_TOKEN,
        }
    }

    /// The `typ` values taken when the header has one (a header with none is taken).
    pub fn typ(mut self, typ: &'a [&'a str]) -> Self {
        self.typ = typ;
        self
    }

    /// The most bytes of a token, at most [`MAX_ID_TOKEN`] whatever is asked.
    pub fn max_len(mut self, bytes: usize) -> Self {
        self.max_len = bytes.min(MAX_ID_TOKEN);
        self
    }
}

/// A token whose signature is good: the `kid` of the key that verified it and its payload, still unread bytes.
///
/// The payload must only be read through the strict JSON reader of this crate (no repeated member name); a plain
/// `serde_json::from_slice` keeps the last of two members with one name.
pub struct Signed {
    pub kid: String,
    pub payload: Vec<u8>,
}

impl fmt::Debug for Signed {
    /// The `kid` and the size of the payload: no claim value reaches a log line through `{:?}`.
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Signed")
            .field("kid", &self.kid)
            .field("payload_len", &self.payload.len())
            .finish()
    }
}

/// Why a token is refused. The words say which rule and never repeat anything the token said.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum VerifyError {
    /// Over the size bound of its kind; refused before any work.
    TooLong,
    /// Not three plain base64url segments, or a header that is not one JSON object (a member name twice, text that is
    /// not UTF-8, nesting too deep). The payload is not parsed here: its claims are checked in 5a-2.
    Malformed,
    /// `alg` is not `RS256`.
    BadAlg,
    /// The header carries `jku`, `jwk`, `x5u`, `x5c` or `crit`.
    ForbiddenHeader,
    /// `kid` is missing, not a string, empty or over 256 bytes.
    BadKid,
    /// `typ` is present and not one the caller expects.
    BadTyp,
    /// The key set has no such `kid`: the one refusal for which a caller may fetch the set again.
    UnknownKid,
    /// The key set has the `kid`, and the rules refuse that key.
    KeyRefused,
    /// The signature is not the key's signature over the token.
    BadSignature,
}

impl VerifyError {
    /// A stable code for a log line or an error body; the same text as `Display`.
    pub fn code(&self) -> &'static str {
        match self {
            VerifyError::TooLong => "token_too_long",
            VerifyError::Malformed => "token_malformed",
            VerifyError::BadAlg => "alg_not_allowed",
            VerifyError::ForbiddenHeader => "header_not_allowed",
            VerifyError::BadKid => "kid_invalid",
            VerifyError::BadTyp => "typ_not_allowed",
            VerifyError::UnknownKid => "kid_unknown",
            VerifyError::KeyRefused => "key_not_allowed",
            VerifyError::BadSignature => "signature_invalid",
        }
    }
}

impl fmt::Display for VerifyError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.code())
    }
}

impl std::error::Error for VerifyError {}

/// Checks a compact JWT against a key set: its shape, its header, its key and its signature.
pub fn verify_signature(
    token: &str,
    jwks: &Jwks,
    accept: &Accept<'_>,
) -> Result<Signed, VerifyError> {
    if token.len() > accept.max_len {
        return Err(VerifyError::TooLong);
    }
    let mut parts = token.split('.');
    let (Some(head), Some(body), Some(sig), None) =
        (parts.next(), parts.next(), parts.next(), parts.next())
    else {
        return Err(VerifyError::Malformed);
    };
    if !token.is_ascii() || head.is_empty() || body.is_empty() || sig.is_empty() {
        return Err(VerifyError::Malformed);
    }
    let kid = header::read(&decode(head)?, accept.typ)?;
    let key = match jwks.get(&kid) {
        Lookup::Found(key) => key,
        Lookup::Refused => return Err(VerifyError::KeyRefused),
        Lookup::Unknown => return Err(VerifyError::UnknownKid),
    };
    let signed = &token[..head.len() + 1 + body.len()];
    if !key.verify(signed.as_bytes(), &decode(sig)?) {
        return Err(VerifyError::BadSignature);
    }
    Ok(Signed {
        kid,
        payload: decode(body)?,
    })
}

/// One segment, canonical base64url: no padding, no other alphabet, no bits left over in the last character.
fn decode(segment: &str) -> Result<Vec<u8>, VerifyError> {
    B64.decode(segment).map_err(|_| VerifyError::Malformed)
}
