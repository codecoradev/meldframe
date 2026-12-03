//! The ID token: the answer to one login, and to no other.
//!
//! On top of [`verify`] (the signature, `iss` equal to the issuer found by discovery, `aud` holding the client id, the
//! times with their leeway) this adds what only an ID token says. In this order:
//!
//! 1. `events` is not there: it is the mark of a logout token, which carries it and no `nonce`. `typ` says so too when
//!    the header has one (an ID token's is `JWT` or nothing; `at+jwt` and `logout+jwt` are refused by [`Accept`]), but
//!    a header with none is taken, so the claim is what tells the two apart.
//! 2. `nonce` is a string and equal, without stopping at the first difference, to the one of the attempt that the
//!    callback proved ([`Redeemed`]). A token with none (an access token, say) is refused here.
//! 3. `azp`: when `aud` has more than one entry it is there and is the client id; when `aud` has one entry it may be
//!    left out, and if it is there at all it is the client id.
//! 4. `sub` is a non-empty string, and `sid`, when there, a non-empty string of at most 255 bytes.
//! 5. `iat` is not before the attempt began (less the leeway): a token with this attempt's nonce cannot have been
//!    issued before the nonce existed.
//!
//! The life of the token is capped by the caller ([`MAX_ID_TOKEN_LIFETIME_SECS`] is the cap this crate recommends):
//! an ID token is read once, at the callback, and its access token and itself are dropped at once.

use crate::claims::{ConfigError, Expect, LEEWAY_SECS};
use crate::code::text_of_code;
use crate::login::Redeemed;
use crate::verify::{Accept, Verified, VerifyError, verify};
use crate::{Claims, Jwks};
use serde_json::Value;
use std::fmt;
use subtle::ConstantTimeEq;

/// The longest life this crate recommends for an ID token: one hour. The caller passes the cap it holds; a cap
/// that is left out is a cap that is not checked.
pub const MAX_ID_TOKEN_LIFETIME_SECS: u64 = 3600;
const MAX_SID: usize = 255;

/// What the caller expects of an ID token: who issued it, which client it is for, when it is and the longest life.
#[derive(Debug, Clone)]
pub struct IdTokenRules<'a> {
    expect: Expect<'a>,
    client_id: &'a str,
}

impl<'a> IdTokenRules<'a> {
    /// An ID token from `issuer` (the one discovery named) for `client_id`, judged at `now` (seconds since the epoch,
    /// the caller's clock), whose `exp - iat` is at most `max_lifetime` seconds. An empty issuer or client id is a
    /// setting that was never filled in, and is refused.
    pub fn new(
        issuer: &'a str,
        client_id: &'a str,
        now: u64,
        max_lifetime: u64,
    ) -> Result<Self, ConfigError> {
        Ok(IdTokenRules {
            expect: Expect::new(issuer, client_id, now, max_lifetime)?,
            client_id,
        })
    }
}

/// An ID token that passed every check.
pub struct IdToken {
    verified: Verified,
    subject: String,
    sid: Option<String>,
}

impl IdToken {
    /// The subject: a non-empty string of at most 255 bytes.
    pub fn subject(&self) -> &str {
        &self.subject
    }
    /// The provider's session id, when the token has one: a non-empty string of at most 255 bytes.
    pub fn sid(&self) -> Option<&str> {
        self.sid.as_deref()
    }
    /// The `kid` of the key that verified the token.
    pub fn kid(&self) -> &str {
        &self.verified.kid
    }
    /// Every claim, for the ones this crate does not judge (a display name, say). The text in them is the sender's.
    pub fn claims(&self) -> &Claims {
        &self.verified.claims
    }
}

impl fmt::Debug for IdToken {
    /// The `kid` and the shape of the claims: no claim value reaches a log line through `{:?}`.
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("IdToken")
            .field("kid", &self.verified.kid)
            .field("claims", &self.verified.claims)
            .finish()
    }
}

/// Checks the ID token the code exchange returned against the attempt the callback proved.
pub fn verify_id_token(
    token: &str,
    jwks: &Jwks,
    attempt: &Redeemed,
    rules: &IdTokenRules<'_>,
) -> Result<IdToken, IdTokenError> {
    let verified =
        verify(token, jwks, &Accept::id_token(), &rules.expect).map_err(IdTokenError::Token)?;
    let claims = &verified.claims;
    if claims.get("events").is_some() {
        return Err(IdTokenError::NotAnIdToken);
    }
    match claims.get("nonce") {
        None => return Err(IdTokenError::NonceMissing),
        Some(Value::String(nonce)) => {
            if !bool::from(nonce.as_bytes().ct_eq(attempt.nonce().as_bytes())) {
                return Err(IdTokenError::NonceMismatch);
            }
        }
        Some(_) => return Err(IdTokenError::NonceInvalid),
    }
    match claims.get("azp") {
        None if claims.audience().len() > 1 => return Err(IdTokenError::AzpMissing),
        Some(azp) if azp.as_str() != Some(rules.client_id) => {
            return Err(IdTokenError::AzpMismatch);
        }
        _ => {}
    }
    let subject = match claims.subject() {
        Some(sub) if !sub.is_empty() => sub.to_owned(),
        _ => return Err(IdTokenError::SubjectMissing),
    };
    let sid = match claims.get("sid") {
        None => None,
        Some(Value::String(sid)) if !sid.is_empty() && sid.len() <= MAX_SID => Some(sid.clone()),
        Some(_) => return Err(IdTokenError::SidInvalid),
    };
    if claims.issued_at().saturating_add(LEEWAY_SECS) < attempt.created_at() {
        return Err(IdTokenError::NotForThisAttempt);
    }
    Ok(IdToken {
        verified,
        subject,
        sid,
    })
}

/// Why an ID token is refused. The words say which rule and never repeat anything the token said.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum IdTokenError {
    /// The signature, the header, `iss`, `aud` or a time (the rules of [`verify`], and the size and `typ` of an ID
    /// token).
    Token(VerifyError),
    /// The token has an `events` claim: it is a logout token.
    NotAnIdToken,
    /// There is no `nonce`.
    NonceMissing,
    /// The `nonce` is not a string.
    NonceInvalid,
    /// The `nonce` is not the one of this attempt.
    NonceMismatch,
    /// `aud` has several entries and there is no `azp`.
    AzpMissing,
    /// `azp` is not a string equal to the client id.
    AzpMismatch,
    /// There is no `sub`, or it is empty.
    SubjectMissing,
    /// `sid` is there and is not a non-empty string of at most 255 bytes.
    SidInvalid,
    /// `iat` is before the attempt began, less the leeway.
    NotForThisAttempt,
}

impl IdTokenError {
    /// A stable code for a log line; the same text as `Display`.
    pub fn code(&self) -> &'static str {
        match self {
            IdTokenError::Token(e) => e.code(),
            IdTokenError::NotAnIdToken => "id_token_events_present",
            IdTokenError::NonceMissing => "id_token_nonce_missing",
            IdTokenError::NonceInvalid => "id_token_nonce_invalid",
            IdTokenError::NonceMismatch => "id_token_nonce_mismatch",
            IdTokenError::AzpMissing => "id_token_azp_missing",
            IdTokenError::AzpMismatch => "id_token_azp_mismatch",
            IdTokenError::SubjectMissing => "id_token_sub_missing",
            IdTokenError::SidInvalid => "id_token_sid_invalid",
            IdTokenError::NotForThisAttempt => "id_token_before_attempt",
        }
    }
    /// The `login_error` of the page the person is sent back to: `token` for every one of these (ADR-0022: eight
    /// stable codes, no detail).
    pub fn login_error(&self) -> &'static str {
        "token"
    }
}

text_of_code!(IdTokenError);
