//! The back-channel logout token (ADR-0022; OpenID Connect Back-Channel Logout 1.0 section 2.4): what the provider posts
//! to say that a person's session there has ended.
//!
//! On top of [`verify`] (the signature, `iss` equal to the issuer, `aud` holding the web client id, `exp` and `iat`
//! required, the times with their leeway, at most 8 KiB, and a header whose `typ` is there and is `logout+jwt`) this
//! adds what only a logout token says. In this order:
//!
//! 1. `aud` is the web client and nothing else: one entry (a token for several clients is not the one the provider sends
//!    to each of them).
//! 2. `events` is there and is an object whose one member is
//!    `http://schemas.openid.net/event/backchannel-logout`, written to the byte, with an empty object as its value. No other
//!    member, and no other value: the specification allows other event types and a non-empty value, and the ADR asks for the member,
//!    so this is the stricter reading (a token that says more than a back-channel logout is not read as one).
//! 3. No `nonce`, whatever it holds: an ID token has one, a logout token must not.
//! 4. `azp`, when there, is the web client.
//! 5. `sub`, when there, is a non-empty string; `sid`, when there, a non-empty string of at most 255 bytes; and one of the
//!    two is there. A claim that is there and is bad is refused even when the other is good.
//! 6. `jti` is a good id ([`crate::JtiError`]); the replay set remembers it ([`crate::ReplaySet`]).
//!
//! The life is at most [`MAX_LOGOUT_LIFETIME_SECS`] after `iat`. A token that passes says nothing about which sessions end:
//! the caller ends the sessions with that `sid`, and when none matches, every session of that `sub` (fail closed).

use crate::claims::{ConfigError, Expect};
use crate::code::text_of_code;
use crate::jti::{self, JtiError};
use crate::verify::{Accept, Verified, VerifyError, verify};
use crate::{Claims, Jwks};
use serde_json::Value;
use std::fmt;

/// The longest life of a logout token: 120 seconds after `iat` (ADR-0022).
pub const MAX_LOGOUT_LIFETIME_SECS: u64 = 120;
/// The one member of `events` of a back-channel logout token.
pub const BACKCHANNEL_LOGOUT_EVENT: &str = "http://schemas.openid.net/event/backchannel-logout";
const MAX_SID: usize = 255;

/// What the caller expects of a logout token: who issued it, which client it is for, and when it is.
#[derive(Debug, Clone)]
pub struct LogoutRules<'a> {
    expect: Expect<'a>,
    client_id: &'a str,
}

impl<'a> LogoutRules<'a> {
    /// A logout token from `issuer` for the web client `client_id`, judged at `now` (seconds since the epoch, the
    /// caller's clock), whose `exp - iat` is at most [`MAX_LOGOUT_LIFETIME_SECS`]. An empty issuer or client id is a
    /// setting that was never filled in, and is refused.
    pub fn new(issuer: &'a str, client_id: &'a str, now: u64) -> Result<Self, ConfigError> {
        Ok(LogoutRules {
            expect: Expect::new(issuer, client_id, now, MAX_LOGOUT_LIFETIME_SECS)?,
            client_id,
        })
    }
}

/// A logout token that passed every check. Holding one is the proof that it is the provider's and is well formed; it is
/// not yet a logout: [`crate::ReplaySet::accept`] takes it, once, and only the [`crate::AcceptedLogout`] that comes of
/// it says whose session to end.
pub struct LogoutToken {
    verified: Verified,
    subject: Option<String>,
    sid: Option<String>,
    jti: String,
}

impl LogoutToken {
    /// What the token says and the replay set takes: the subject, the session id, the `jti` and `exp`. The subject and the
    /// session id are readable only from the [`crate::AcceptedLogout`] that [`crate::ReplaySet::accept`] makes of the
    /// token, so no caller ends a session on a token whose `jti` nothing has remembered.
    pub(crate) fn into_parts(self) -> (Option<String>, Option<String>, String, u64) {
        let expires_at = self.expires_at();
        (self.subject, self.sid, self.jti, expires_at)
    }
    /// The `jti`: 1 to 255 bytes of visible ASCII.
    pub fn jti(&self) -> &str {
        &self.jti
    }
    /// `iat`, in seconds.
    pub fn issued_at(&self) -> u64 {
        self.claims().issued_at()
    }
    /// `exp`, in seconds.
    pub fn expires_at(&self) -> u64 {
        self.claims().expires_at()
    }
    /// The `kid` of the key that verified the token.
    pub fn kid(&self) -> &str {
        &self.verified.kid
    }

    fn claims(&self) -> &Claims {
        &self.verified.claims
    }
}

impl fmt::Debug for LogoutToken {
    /// The `kid` and the shape of the claims: no claim value reaches a log line through `{:?}`.
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("LogoutToken")
            .field("kid", &self.verified.kid)
            .field("claims", &self.verified.claims)
            .finish()
    }
}

/// Checks a logout token against the key set and the rules. The replay of its `jti` is the caller's, next.
pub fn verify_logout_token(
    token: &str,
    jwks: &Jwks,
    rules: &LogoutRules<'_>,
) -> Result<LogoutToken, LogoutError> {
    let verified =
        verify(token, jwks, &Accept::logout_token(), &rules.expect).map_err(LogoutError::Token)?;
    let claims = &verified.claims;
    if claims.audience().len() != 1 {
        return Err(LogoutError::AudienceNotSole);
    }
    match claims.get("events") {
        None => return Err(LogoutError::EventsMissing),
        Some(events) if !is_backchannel_event(events) => return Err(LogoutError::EventsInvalid),
        Some(_) => {}
    }
    if claims.get("nonce").is_some() {
        return Err(LogoutError::NoncePresent);
    }
    if claims
        .get("azp")
        .is_some_and(|azp| azp.as_str() != Some(rules.client_id))
    {
        return Err(LogoutError::AzpMismatch);
    }
    // `verify` has refused a `sub` that is not a string of at most 255 bytes; an empty one is refused here.
    let subject = match claims.get("sub") {
        None => None,
        Some(Value::String(sub)) if !sub.is_empty() => Some(sub.clone()),
        Some(_) => return Err(LogoutError::SubjectInvalid),
    };
    let sid = match claims.get("sid") {
        None => None,
        Some(Value::String(sid)) if !sid.is_empty() && sid.len() <= MAX_SID => Some(sid.clone()),
        Some(_) => return Err(LogoutError::SidInvalid),
    };
    if subject.is_none() && sid.is_none() {
        return Err(LogoutError::NoSubjectOrSid);
    }
    let jti = jti::read(claims).map_err(LogoutError::Jti)?;
    Ok(LogoutToken {
        verified,
        subject,
        sid,
        jti,
    })
}

/// Whether `events` is exactly `{"http://schemas.openid.net/event/backchannel-logout": {}}`.
fn is_backchannel_event(events: &Value) -> bool {
    let Some(members) = events.as_object() else {
        return false;
    };
    members.len() == 1
        && members
            .get(BACKCHANNEL_LOGOUT_EVENT)
            .and_then(Value::as_object)
            .is_some_and(|value| value.is_empty())
}

/// Why a logout token is refused. The words say which rule and never repeat anything the token said.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LogoutError {
    /// The signature, the header (`typ` must be there and be `logout+jwt`), `iss`, `aud`, or a time (the rules of
    /// [`verify`], and the size of a logout token).
    Token(VerifyError),
    /// `aud` has more than one entry.
    AudienceNotSole,
    /// There is no `events` claim: this is not a logout token.
    EventsMissing,
    /// `events` is not exactly the back-channel logout member with an empty object.
    EventsInvalid,
    /// The token has a `nonce`.
    NoncePresent,
    /// `azp` is there and is not the web client.
    AzpMismatch,
    /// `sub` is there and is empty.
    SubjectInvalid,
    /// `sid` is there and is not a non-empty string of at most 255 bytes.
    SidInvalid,
    /// There is neither a `sub` nor a `sid`: nothing says whose session ended.
    NoSubjectOrSid,
    /// The `jti` is missing or is not a good id.
    Jti(JtiError),
}

impl LogoutError {
    /// A stable code for a log line; the same text as `Display`.
    pub fn code(&self) -> &'static str {
        match self {
            LogoutError::Token(e) => e.code(),
            LogoutError::AudienceNotSole => "logout_token_audience_not_sole",
            LogoutError::EventsMissing => "logout_token_events_missing",
            LogoutError::EventsInvalid => "logout_token_events_invalid",
            LogoutError::NoncePresent => "logout_token_nonce_present",
            LogoutError::AzpMismatch => "logout_token_azp_mismatch",
            LogoutError::SubjectInvalid => "logout_token_sub_invalid",
            LogoutError::SidInvalid => "logout_token_sid_invalid",
            LogoutError::NoSubjectOrSid => "logout_token_sub_and_sid_missing",
            LogoutError::Jti(e) => e.code(),
        }
    }
}

text_of_code!(LogoutError);
