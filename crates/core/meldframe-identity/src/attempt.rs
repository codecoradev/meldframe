//! Login attempts: the record a person's browser comes back to after the identity provider (ADR-0022).
//!
//! An attempt holds the `state`, the `nonce` and the PKCE verifier of one login, drawn by the caller (the pure core of
//! `meldframe-oidc` makes them), and where to send the person afterwards. It lives 10 minutes, is read once and deleted
//! in the same step ([`crate::IdentityStore::take_login`]), and is found by the name of the login cookie, the SHA-256 of
//! its value, so a leaked table holds no cookie that is still good. At most [`MAX_LIVE_ATTEMPTS`] are live; the cap per
//! address is kept in memory by the route, which is why no address is stored here.

use meldframe_auth::SessionLimits;

use crate::IdentityError;
use crate::digest::{digest_type, secret_type};

/// How long a login attempt lives: 10 minutes, reached at `>=` (ADR-0022).
pub const ATTEMPT_LIFE_MS: u64 = 600_000;
/// The most live login attempts the store holds (ADR-0022); one more is refused.
pub const MAX_LIVE_ATTEMPTS: usize = 1_000;
/// The longest `return_to` in bytes (ADR-0022).
pub const MAX_RETURN_TO: usize = 512;
/// The shortest and the longest secret of an attempt in characters: the bounds of RFC 7636 for a verifier, which the
/// `state` and the `nonce` of 43 characters also meet.
pub const SECRET_LEN: std::ops::RangeInclusive<usize> = 43..=128;

digest_type!(
    /// The name of a login attempt: the SHA-256 of the value of its login cookie, and the key of its row. `Debug` shows
    /// nothing of it.
    AttemptName,
    false
);

secret_type!(
    /// The value of the login cookie, made from bytes the caller drew from a secure source: it binds the attempt to
    /// the browser that began it. `Debug` shows nothing of it.
    AttemptSecret,
    AttemptName
);

/// Whether an attempt made at `created` is still live at `now`: under [`ATTEMPT_LIFE_MS`] old, and not made more than
/// the leeway of the session limits ahead of the clock (a row from a clock that went back is not live for ever).
pub fn attempt_live(now: u64, created: u64) -> bool {
    created <= now.saturating_add(SessionLimits::SKEW_MS)
        && now.saturating_sub(created) < ATTEMPT_LIFE_MS
}

/// Where the person goes after signing in: a relative path of the server's own origin. Anything else is the root.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ReturnTo(String);

impl ReturnTo {
    /// The path of a `return_to` query parameter: at most [`MAX_RETURN_TO`] bytes starting with a single `/`, no `//`
    /// anywhere, no `\`, and no control or hidden character; a value that breaks a rule is `/`, never cleaned (a
    /// cleaned address is another address, and an open redirect is built that way).
    pub fn from_query(raw: &str) -> Self {
        let plain = meldframe_text::plain(raw, MAX_RETURN_TO, MAX_RETURN_TO).is_ok();
        let relative = raw.starts_with('/') && !raw.contains("//") && !raw.contains('\\');
        if plain && relative {
            Self(raw.to_owned())
        } else {
            Self::root()
        }
    }

    /// The root path, `/`.
    pub fn root() -> Self {
        Self("/".to_owned())
    }

    /// The path.
    pub fn as_str(&self) -> &str {
        &self.0
    }
}

/// A secret of an attempt is sound when its length is within [`SECRET_LEN`] and it is made of the unreserved characters
/// of RFC 3986 (the alphabet of a PKCE verifier, which base64url text is within).
fn sound_secret(s: &str) -> bool {
    SECRET_LEN.contains(&s.len())
        && s.bytes()
            .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'-' | b'.' | b'_' | b'~'))
}

/// What a store needs to begin a login: the three secrets and where to go back to.
#[derive(Clone, PartialEq, Eq)]
pub struct NewLoginAttempt {
    state: String,
    nonce: String,
    verifier: String,
    return_to: ReturnTo,
}

impl NewLoginAttempt {
    /// An attempt from its parts. Each secret is 43 to 128 characters of the unreserved set and no two are equal (an
    /// equal pair is one draw used twice); otherwise [`IdentityError::BadAttempt`].
    pub fn new(
        state: &str,
        nonce: &str,
        verifier: &str,
        return_to: ReturnTo,
    ) -> Result<Self, IdentityError> {
        let sound = [state, nonce, verifier].into_iter().all(sound_secret);
        let alike = state == nonce || state == verifier || nonce == verifier;
        if !sound || alike {
            return Err(IdentityError::BadAttempt);
        }
        Ok(Self {
            state: state.to_owned(),
            nonce: nonce.to_owned(),
            verifier: verifier.to_owned(),
            return_to,
        })
    }

    /// The same parts, stamped with the time the attempt began: what a store writes.
    pub fn begun(self, created_ms: u64) -> LoginAttempt {
        LoginAttempt {
            state: self.state,
            nonce: self.nonce,
            verifier: self.verifier,
            return_to: self.return_to,
            created_ms,
        }
    }
}

impl std::fmt::Debug for NewLoginAttempt {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("NewLoginAttempt(<redacted>)")
    }
}

/// A login attempt as the store holds it, read once by [`crate::IdentityStore::take_login`]. It is judged by the
/// login flow (`Attempt::finish` of `meldframe-oidc` compares the state first and the age last), so the store gives it
/// back whatever its age. `Debug` shows nothing of the secrets.
#[derive(Clone, PartialEq, Eq)]
pub struct LoginAttempt {
    state: String,
    nonce: String,
    verifier: String,
    return_to: ReturnTo,
    created_ms: u64,
}

impl LoginAttempt {
    /// The `state` of the authorization request.
    pub fn state(&self) -> &str {
        &self.state
    }

    /// The `nonce` of the authorization request.
    pub fn nonce(&self) -> &str {
        &self.nonce
    }

    /// The PKCE verifier.
    pub fn verifier(&self) -> &str {
        &self.verifier
    }

    /// Where to send the person after they signed in.
    pub fn return_to(&self) -> &ReturnTo {
        &self.return_to
    }

    /// When the attempt began, in milliseconds.
    pub fn created_ms(&self) -> u64 {
        self.created_ms
    }

    /// Whether the attempt is still live at `now`: see [`attempt_live`].
    pub fn is_live(&self, now: u64) -> bool {
        attempt_live(now, self.created_ms)
    }
}

impl std::fmt::Debug for LoginAttempt {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("LoginAttempt")
            .field("return_to", &self.return_to)
            .field("created_ms", &self.created_ms)
            .finish_non_exhaustive()
    }
}
