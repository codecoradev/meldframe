//! The access token: the credential of an agent, checked on every call (ADR-0022).
//!
//! On top of [`verify`] (the signature, `iss` equal to the issuer, `aud` holding the resource, the times with their
//! leeway, `typ` `at+jwt`, `JWT` or absent, at most 4,096 bytes) this adds what only an access token says. In this
//! order:
//!
//! 1. No `events` and no `nonce`: the first is the mark of a logout token and the second of an ID token, and a header with
//!    no `typ` is taken, so the claim is what tells the three apart when a token also names this resource.
//! 2. `sub` is a non-empty string.
//! 3. The client is `client_id` or `azp`, a plain client id (visible ASCII, at most 2,048 bytes); when both are there they
//!    are equal, and one that is there and is not a plain client id is refused, never skipped for the other.
//! 4. With [`TierMode::Required`], `scope` is there, is a text and is a good one ([`crate::scope_words`]: a word that
//!    appears twice is read once). With [`TierMode::Off`] the claim is **not read at all** and never refuses a token: the
//!    tiers do not travel in it, so an odd text from the issuer must not end every connection.
//! 5. `jti`, when the token has one, is a good id ([`JtiError`]); a token with none is read as it is. The token is a
//!    bearer credential and not one-time, so nothing remembers the id and nothing needs it: the grant table, the short
//!    life and the audience are the controls. Gatehouse's discovery document does not list `jti` among the claims it
//!    issues (`claims_supported` of its labs instance, 10 Dec 2026), so a token without one must be a good one.
//! 6. With [`TierMode::Required`], the word `meldframe:read` is among the scope words.
//!
//! `sub` and the `jti` are held to a length (and the `jti` to visible ASCII); `sub` has no character rule beyond that, so
//! a control character, a right-to-left override or a NUL passes in it, and a `jti` may hold a quote or a backslash.
//! Neither is text to log or to show as it is: a caller (the grant table, the log, the screens) writes them only through
//! the one place that makes text safe where it enters the app layer (rule U9), never raw.
//!
//! The life is at most [`MAX_LIFETIME_SECS`]; a caller may lower the cap and never raise it. The tiers a call may reach
//! are [`AccessToken::effective_tiers`]: in `Off` the grant's cap alone, in `Required` the tiers the token names within
//! the cap, never more than the cap either way. A refusal of any of these is a `401 invalid_token` for the caller to
//! answer; the codes are for the log.

use crate::Jwks;
use crate::authorize::plain_client_id;
use crate::claims::{ConfigError, Expect, MAX_LIFETIME_SECS};
use crate::code::text_of_code;
use crate::jti::{self, JtiError};
use crate::resource::Resource;
use crate::scope::{ScopeError, TierSet, scope_words};
use crate::verify::{Accept, Verified, VerifyError, verify};
use serde_json::Value;
use std::fmt;

/// Whether the tiers travel in the token (`MELDFRAME_TIER_SCOPES`, ADR-0022). There is no default: a caller says.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TierMode {
    /// The tiers of a grant are its cap alone; the words of the token are not consulted.
    Off,
    /// The token must name `meldframe:read`, and the tiers are the ones it names within the cap.
    Required,
}

/// What the caller expects of an access token: who issued it, which resource it is for, when it is and the longest life.
#[derive(Debug, Clone)]
pub struct AccessRules<'a> {
    expect: Expect<'a>,
    mode: TierMode,
}

impl<'a> AccessRules<'a> {
    /// An access token from `issuer` for `resource`, judged at `now` (seconds since the epoch, the caller's clock),
    /// with a life of at most [`MAX_LIFETIME_SECS`]. An empty issuer is a setting that was never filled in.
    pub fn new(
        issuer: &'a str,
        resource: &'a Resource,
        now: u64,
        mode: TierMode,
    ) -> Result<Self, ConfigError> {
        Ok(AccessRules {
            expect: Expect::new(issuer, resource.as_str(), now, MAX_LIFETIME_SECS)?,
            mode,
        })
    }

    /// A shorter cap on `exp - iat`, in seconds. A value above [`MAX_LIFETIME_SECS`] changes nothing.
    pub fn max_lifetime(mut self, secs: u64) -> Self {
        self.expect = self.expect.capped(secs);
        self
    }
}

/// An access token that passed every check.
pub struct AccessToken {
    verified: Verified,
    subject: String,
    client_id: String,
    scopes: Vec<String>,
    tiers: TierSet,
    jti: Option<String>,
    mode: TierMode,
}

impl AccessToken {
    /// The subject: a non-empty string of at most 255 bytes.
    pub fn subject(&self) -> &str {
        &self.subject
    }
    /// The client the token was issued to: `client_id`, or `azp`.
    pub fn client_id(&self) -> &str {
        &self.client_id
    }
    /// The words of the `scope`, in order of first appearance, none twice. Empty with [`TierMode::Off`], where the claim
    /// is not read.
    pub fn scopes(&self) -> &[String] {
        &self.scopes
    }
    /// The tiers the token's `scope` names: the words `meldframe:read`, `meldframe:change` and `meldframe:delete`,
    /// exactly. **Not for authorization**: with [`TierMode::Off`] the claim is not read and this is no tier at all, and in
    /// either mode only [`AccessToken::effective_tiers`] says what a call may reach.
    pub fn claimed_tiers(&self) -> TierSet {
        self.tiers
    }
    /// The tiers a call with this token may reach, given the cap of its grant. With the tier words off it is the cap; when
    /// required it is the tiers the token names that the cap holds. Never more than the cap, and an empty set grants
    /// nothing: with an empty cap it is no tier at all, and the rule of ADR-0022 that an unreadable cap leaves Read only
    /// is the caller's, which reads the grant, not this function's.
    pub fn effective_tiers(&self, cap: TierSet) -> TierSet {
        match self.mode {
            TierMode::Off => cap,
            TierMode::Required => self.tiers.intersect(cap),
        }
    }
    /// The `jti` when the token has one: 1 to 255 bytes of visible ASCII.
    pub fn jti(&self) -> Option<&str> {
        self.jti.as_deref()
    }
    /// `iat`, in seconds: the grant's `not_before` rule reads it.
    pub fn issued_at(&self) -> u64 {
        self.verified.claims.issued_at()
    }
    /// `exp`, in seconds: a socket opened with this token ends then.
    pub fn expires_at(&self) -> u64 {
        self.verified.claims.expires_at()
    }
    /// The `kid` of the key that verified the token.
    pub fn kid(&self) -> &str {
        &self.verified.kid
    }
}

impl fmt::Debug for AccessToken {
    /// The `kid` and the shape of the claims: no claim value reaches a log line through `{:?}`.
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("AccessToken")
            .field("kid", &self.verified.kid)
            .field("claims", &self.verified.claims)
            .finish()
    }
}

/// Checks an access token against the key set and the rules.
pub fn verify_access_token(
    token: &str,
    jwks: &Jwks,
    rules: &AccessRules<'_>,
) -> Result<AccessToken, AccessError> {
    let verified =
        verify(token, jwks, &Accept::access_token(), &rules.expect).map_err(AccessError::Token)?;
    let claims = &verified.claims;
    if claims.get("events").is_some() || claims.get("nonce").is_some() {
        return Err(AccessError::NotAnAccessToken);
    }
    // A confirmation claim binds the token to a key the sender must prove; nothing here checks the proof.
    if claims.get("cnf").is_some() {
        return Err(AccessError::SenderConstrained);
    }
    let subject = match claims.subject() {
        Some(sub) if !sub.is_empty() => sub.to_owned(),
        _ => return Err(AccessError::SubjectMissing),
    };
    let client_id = client(claims.get("client_id"), claims.get("azp"))?;
    // With the tiers off the claim is not read: no odd text of the issuer's can refuse a token for a word it never uses.
    let scopes = match rules.mode {
        TierMode::Off => Vec::new(),
        TierMode::Required => scope_claim(claims.get("scope")).map_err(AccessError::Scope)?,
    };
    // A `jti` that is there must be a good id; one that is not there is no refusal (see rule 5 above).
    let jti = match claims.get("jti") {
        None => None,
        Some(_) => Some(jti::read(claims).map_err(AccessError::Jti)?),
    };
    let tiers = TierSet::from_words(&scopes);
    if rules.mode == TierMode::Required && !tiers.read() {
        return Err(AccessError::TierMissing);
    }
    Ok(AccessToken {
        verified,
        subject,
        client_id,
        scopes,
        tiers,
        jti,
        mode: rules.mode,
    })
}

/// The client of a token: `client_id` or `azp`, each a plain client id when it is there, equal when both are.
fn client(client_id: Option<&Value>, azp: Option<&Value>) -> Result<String, AccessError> {
    fn plain(claim: Option<&Value>) -> Result<Option<&String>, AccessError> {
        match claim {
            None => Ok(None),
            Some(Value::String(id)) if plain_client_id(id) => Ok(Some(id)),
            Some(_) => Err(AccessError::ClientInvalid),
        }
    }
    match (plain(client_id)?, plain(azp)?) {
        (None, None) => Err(AccessError::ClientMissing),
        (Some(a), Some(b)) if a != b => Err(AccessError::ClientMismatch),
        (Some(id), _) | (None, Some(id)) => Ok(id.clone()),
    }
}

/// The `scope` claim as words: there, a string, and a good text.
fn scope_claim(claim: Option<&Value>) -> Result<Vec<String>, ScopeError> {
    match claim {
        None => Err(ScopeError::Missing),
        Some(Value::String(text)) => scope_words(text),
        Some(_) => Err(ScopeError::NotText),
    }
}

/// Why an access token is refused. The words say which rule and never repeat anything the token said.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AccessError {
    /// The signature, the header, `iss`, `aud`, or a time (the rules of [`verify`], and the size and `typ` of an access
    /// token). [`VerifyError::UnknownKid`] is the one a caller may answer by fetching the key set again.
    Token(VerifyError),
    /// The token has an `events` or a `nonce` claim: it is a logout token or an ID token.
    NotAnAccessToken,
    /// The token has a `cnf` claim: it is bound to a key whose proof this resource does not check (RFC 7800).
    SenderConstrained,
    /// There is no `sub`, or it is empty.
    SubjectMissing,
    /// There is neither `client_id` nor `azp`.
    ClientMissing,
    /// `client_id` or `azp` is there and is not a plain client id.
    ClientInvalid,
    /// `client_id` and `azp` are both there and differ.
    ClientMismatch,
    /// With [`TierMode::Required`], the `scope` is missing or is not a good text.
    Scope(ScopeError),
    /// The `jti` is there and is not a good id.
    Jti(JtiError),
    /// The tier words are required and the token does not name `meldframe:read`.
    TierMissing,
}

impl AccessError {
    /// A stable code for a log line; the same text as `Display`.
    pub fn code(&self) -> &'static str {
        match self {
            AccessError::Token(e) => e.code(),
            AccessError::NotAnAccessToken => "access_token_wrong_kind",
            AccessError::SenderConstrained => "access_token_sender_constrained",
            AccessError::SubjectMissing => "access_token_sub_missing",
            AccessError::ClientMissing => "access_token_client_missing",
            AccessError::ClientInvalid => "access_token_client_invalid",
            AccessError::ClientMismatch => "access_token_client_mismatch",
            AccessError::Scope(e) => e.code(),
            AccessError::Jti(e) => e.code(),
            AccessError::TierMissing => "access_token_tier_missing",
        }
    }
}

text_of_code!(AccessError);
