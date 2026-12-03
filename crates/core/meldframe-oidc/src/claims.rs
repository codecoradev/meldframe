//! The claim checks: what a token whose signature is good must also say, and what the caller expects of it.
//!
//! The clock is the caller's ([`Expect`] carries `now`, in seconds since the epoch), so a test moves it and this crate
//! never reads one. A leeway of [`LEEWAY_SECS`] covers the skew between two clocks (ADR-0022). The checks here hold
//! for every token the issuer signs: access tokens, ID tokens and logout tokens. What belongs to one kind alone (the
//! `client_id` and `azp` of an access token, `scope`, the `nonce` of an ID token, the `events` of a logout token, the
//! replay of `jti`) is read by the slice of that kind from [`Claims::get`] after this.
//!
//! The payload is read only through the strict JSON reader of this crate (no member name twice at any depth, one
//! object, nothing after it), and only from a [`Signed`], so a claim of a token whose signature is not good is never
//! read. Times are whole seconds that name a moment no later than the end of year 9999; a fraction, a string, a
//! negative number or a number beyond that is refused, so no sum of a time and the leeway can overflow.
//!
//! Token type: for an access token and an ID token `Accept` takes a header with no `typ` and one with `JWT`, so
//! confusion of one kind of token for another is defended there by `aud` and by the claims of slices 5b and 6, never by
//! `typ` alone. A logout token is the exception: its `typ` is required and is `logout+jwt` (`Accept::logout_token`),
//! beside the claims that tell it from the other two.

use crate::VerifyError;
use crate::json;
use crate::signed::Signed;
use serde_json::{Map, Value};
use std::fmt;

/// The leeway, in seconds, of `exp`, `nbf` and `iat`: a token is refused from `exp` plus this on, and before `nbf` and
/// `iat` minus this.
pub const LEEWAY_SECS: u64 = 60;
/// The longest life ADR-0022 accepts of a token: 24 hours.
pub const MAX_LIFETIME_SECS: u64 = 24 * 60 * 60;

/// The last second of year 9999: a time claim beyond it is not a time.
const MAX_TIME: u64 = 253_402_300_799;
const MAX_SUBJECT: usize = 255;

/// What the caller expects of a token: who issued it, who it is for, when it is, and the longest life it may have.
///
/// There is no default cap on the life: a caller says one (use [`MAX_LIFETIME_SECS`] for an access token), because a
/// cap that is left out is a cap that is not checked.
#[derive(Debug, Clone)]
pub struct Expect<'a> {
    issuer: &'a str,
    audience: &'a str,
    now: u64,
    max_lifetime: u64,
}

impl<'a> Expect<'a> {
    /// A token from `issuer` whose `aud` is `audience` or contains it, judged at `now` (seconds since the epoch, the
    /// caller's clock), whose `exp - iat` is at most `max_lifetime` seconds.
    ///
    /// An empty issuer or audience is a configuration that was never filled in, not a value to match: it is refused
    /// here, so no token that says `"iss": ""` or `"aud": ""` is ever taken for want of a setting.
    pub fn new(
        issuer: &'a str,
        audience: &'a str,
        now: u64,
        max_lifetime: u64,
    ) -> Result<Self, ConfigError> {
        if issuer.is_empty() {
            return Err(ConfigError::EmptyIssuer);
        }
        if audience.is_empty() {
            return Err(ConfigError::EmptyAudience);
        }
        Ok(Expect {
            issuer,
            audience,
            now,
            max_lifetime,
        })
    }
}

impl Expect<'_> {
    /// The same expectation with a cap on the life that is at most `secs`: a cap can be lowered and never raised.
    pub(crate) fn capped(mut self, secs: u64) -> Self {
        self.max_lifetime = self.max_lifetime.min(secs);
        self
    }
}

/// Why an [`Expect`] cannot be made: a setting that is empty.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ConfigError {
    /// The expected issuer is empty.
    EmptyIssuer,
    /// The expected audience is empty.
    EmptyAudience,
}

impl ConfigError {
    /// A stable code for a log line.
    pub fn code(&self) -> &'static str {
        match self {
            ConfigError::EmptyIssuer => "expected_issuer_empty",
            ConfigError::EmptyAudience => "expected_audience_empty",
        }
    }
}

impl fmt::Display for ConfigError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            ConfigError::EmptyIssuer => "the expected issuer is empty",
            ConfigError::EmptyAudience => "the expected audience is empty",
        })
    }
}

impl std::error::Error for ConfigError {}

/// The claims of a token that passed every check, with the others still readable by name.
///
/// Text in a claim is the sender's and is not made safe here: the caller does that where it enters the app layer.
pub struct Claims {
    all: Map<String, Value>,
    audience: Vec<String>,
    issued_at: u64,
    expires_at: u64,
    not_before: Option<u64>,
}

impl fmt::Debug for Claims {
    /// The times and the number of claims: no claim text reaches a log line through `{:?}`.
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Claims")
            .field("issued_at", &self.issued_at)
            .field("expires_at", &self.expires_at)
            .field("not_before", &self.not_before)
            .field("claims", &self.all.len())
            .finish()
    }
}

impl Claims {
    /// The issuer, equal to the one expected.
    pub fn issuer(&self) -> &str {
        self.str("iss").unwrap_or_default()
    }
    /// The subject, a string of at most 255 bytes when present (a token with none is the caller's to refuse).
    pub fn subject(&self) -> Option<&str> {
        self.str("sub")
    }
    /// The audience as a list (a lone string is a list of one); it contains the one expected.
    pub fn audience(&self) -> &[String] {
        &self.audience
    }
    /// `iat`, in seconds.
    pub fn issued_at(&self) -> u64 {
        self.issued_at
    }
    /// `exp`, in seconds.
    pub fn expires_at(&self) -> u64 {
        self.expires_at
    }
    /// `nbf`, in seconds, when the token has one.
    pub fn not_before(&self) -> Option<u64> {
        self.not_before
    }
    /// Any claim by name, from the strict reader's object.
    pub fn get(&self, name: &str) -> Option<&Value> {
        self.all.get(name)
    }
    /// Any claim by name, when it is a string.
    pub fn str(&self, name: &str) -> Option<&str> {
        self.get(name).and_then(Value::as_str)
    }
    /// Every claim, for a slice that reads its own (`scope`, `client_id`, `azp`, `nonce`, `events`).
    pub fn raw(&self) -> &Map<String, Value> {
        &self.all
    }
}

/// Reads and checks the payload of a token whose signature is good.
///
/// The order is part of the contract: the one object, `iss`, `aud`, `sub`, the shape of the three times, and only then
/// the time itself (`iat` ahead of the clock, `nbf` ahead, `exp` behind), the order of `iat` and `exp`, `nbf` before
/// `exp`, and the cap. Private to the crate: [`crate::verify`] is the one way in.
pub(crate) fn read_claims(signed: &Signed, expect: &Expect<'_>) -> Result<Claims, VerifyError> {
    let all = json::object(signed.payload()).ok_or(VerifyError::Malformed)?;
    if all.get("iss").and_then(Value::as_str) != Some(expect.issuer) {
        return Err(VerifyError::BadIssuer);
    }
    let audience = audience(all.get("aud"))?;
    if !audience.iter().any(|a| a == expect.audience) {
        return Err(VerifyError::BadAudience);
    }
    if all
        .get("sub")
        .is_some_and(|s| s.as_str().is_none_or(|s| s.len() > MAX_SUBJECT))
    {
        return Err(VerifyError::BadSubject);
    }
    let expires_at = time(&all, "exp", VerifyError::BadExp)?.ok_or(VerifyError::BadExp)?;
    let issued_at = time(&all, "iat", VerifyError::BadIat)?.ok_or(VerifyError::BadIat)?;
    let not_before = time(&all, "nbf", VerifyError::BadNbf)?;
    // `now` is the caller's number, so the sum saturates rather than wrap into a time near zero.
    let latest_ahead = expect.now.saturating_add(LEEWAY_SECS);
    if issued_at > latest_ahead {
        return Err(VerifyError::IssuedInFuture);
    }
    if not_before.is_some_and(|nbf| nbf > latest_ahead) {
        return Err(VerifyError::NotYetValid);
    }
    if expires_at + LEEWAY_SECS <= expect.now {
        return Err(VerifyError::Expired);
    }
    if expires_at <= issued_at {
        return Err(VerifyError::BadExp);
    }
    if not_before.is_some_and(|nbf| nbf >= expires_at) {
        return Err(VerifyError::BadNbf);
    }
    if expires_at - issued_at > expect.max_lifetime {
        return Err(VerifyError::LifetimeTooLong);
    }
    Ok(Claims {
        all,
        audience,
        issued_at,
        expires_at,
        not_before,
    })
}

/// `aud` as a list: a string, or an array of strings and nothing else.
fn audience(value: Option<&Value>) -> Result<Vec<String>, VerifyError> {
    match value {
        Some(Value::String(one)) => Ok(vec![one.clone()]),
        Some(Value::Array(list)) => list
            .iter()
            .map(|a| a.as_str().map(str::to_owned))
            .collect::<Option<_>>()
            .ok_or(VerifyError::BadAudience),
        _ => Err(VerifyError::BadAudience),
    }
}

/// A time claim: absent, or a whole number of seconds no later than the end of year 9999. `as_u64` is `None` for
/// a string, a negative number and any number written with a fraction or an exponent.
fn time(
    claims: &Map<String, Value>,
    name: &str,
    refused: VerifyError,
) -> Result<Option<u64>, VerifyError> {
    match claims.get(name) {
        None => Ok(None),
        Some(v) => v
            .as_u64()
            .filter(|t| *t <= MAX_TIME)
            .map(Some)
            .ok_or(refused),
    }
}
