//! The pending login: state, nonce and verifier, made from bytes the caller drew, kept as one record, and checked when
//! the person comes back.
//!
//! The crate draws nothing and reads no clock: [`Attempt::begin`] takes 96 random bytes and the time, and
//! [`Attempt::finish`] takes the time again. The record is consumed by `finish`, so one record answers one callback;
//! deleting it from the store in one statement before this is called is the caller's, and the two together are what
//! makes a callback single use. State, nonce and verifier are 256 bits each, so a record that was made from bytes
//! that cannot be random (all alike, or two of the three equal) is refused at the start: a state that equals the
//! verifier would publish the verifier in the URL.

use crate::claims::LEEWAY_SECS;
use crate::code::text_of_code;
use crate::pkce::Verifier;
use base64::Engine as _;
use base64::engine::general_purpose::URL_SAFE_NO_PAD as B64;
use std::fmt;
use subtle::ConstantTimeEq;

/// How long a login attempt lives: 10 minutes (ADR-0022).
pub const ATTEMPT_LIFETIME_SECS: u64 = 600;

/// A login the person has started and not finished.
pub struct Attempt {
    state: String,
    nonce: String,
    verifier: Verifier,
    created_at: u64,
}

impl Attempt {
    /// A new attempt at `now` (seconds since the epoch) from 96 bytes the caller drew from a secure source: the first
    /// 32 are the state, the next 32 the nonce, the last 32 the verifier.
    pub fn begin(entropy: &[u8; 96], now: u64) -> Result<Self, AttemptError> {
        let (state, rest) = entropy.split_at(32);
        let (nonce, verifier) = rest.split_at(32);
        let chunks = [state, nonce, verifier];
        // A chunk of one byte repeated is a stuck generator, whatever the byte; two chunks that are equal are one
        // draw used twice. Random bytes meet neither with probability 2^-248.
        let stuck = chunks.iter().any(|c| c.iter().all(|b| *b == c[0]));
        let twice = state == nonce || state == verifier || nonce == verifier;
        if stuck || twice {
            return Err(AttemptError::WeakEntropy);
        }
        Ok(Attempt {
            state: B64.encode(state),
            nonce: B64.encode(nonce),
            verifier: Verifier::from_bytes(verifier.try_into().expect("32 bytes")),
            created_at: now,
        })
    }

    /// An attempt read back from a store: each part in the shape [`Attempt::begin`] writes it (a state and a nonce of
    /// 43 characters of canonical base64url, a verifier of the RFC's alphabet and length) and no two alike.
    pub fn restore(
        state: &str,
        nonce: &str,
        verifier: &str,
        created_at: u64,
    ) -> Result<Self, AttemptError> {
        let secret = |text: &str| text.len() == 43 && B64.decode(text).is_ok_and(|b| b.len() == 32);
        let verifier = Verifier::parse(verifier).map_err(|_| AttemptError::BadRecord)?;
        let alike = state == nonce || state == verifier.expose() || nonce == verifier.expose();
        if !secret(state) || !secret(nonce) || alike {
            return Err(AttemptError::BadRecord);
        }
        Ok(Attempt {
            state: state.to_owned(),
            nonce: nonce.to_owned(),
            verifier,
            created_at,
        })
    }

    /// The `state` parameter of the authorization URL.
    pub fn state(&self) -> &str {
        &self.state
    }
    /// The `nonce` parameter of the authorization URL.
    pub fn nonce(&self) -> &str {
        &self.nonce
    }
    /// The verifier, for a store.
    pub fn verifier(&self) -> &Verifier {
        &self.verifier
    }
    /// The S256 challenge of the verifier: the `code_challenge` parameter.
    pub fn challenge(&self) -> String {
        self.verifier.challenge()
    }
    /// When the attempt was made, in seconds.
    pub fn created_at(&self) -> u64 {
        self.created_at
    }

    /// Checks what came back on the callback against the record, and consumes the record.
    ///
    /// In this order: the `state` (equal, compared without stopping at the first difference; one of another length
    /// is not equal, so a state of any size is refused with no bound of its own), the `iss` of the response when it
    /// carries one (RFC 9207: equal to `issuer`, to the byte), and the age of the record (under 10 minutes, and not
    /// made ahead of the clock by more than the leeway). The state is first so that no one who does not hold it
    /// learns how old a record is.
    ///
    /// The record cannot be used twice, because it is moved:
    ///
    /// ```compile_fail
    /// use meldframe_oidc::{Attempt, Returned};
    /// let a = Attempt::begin(&std::array::from_fn(|i| i as u8), 0).unwrap();
    /// let r = || Returned { state: "", iss: None };
    /// let _ = a.finish(r(), "https://i.example", 0);
    /// let _ = a.finish(r(), "https://i.example", 0);
    /// ```
    pub fn finish(
        self,
        returned: Returned<'_>,
        issuer: &str,
        now: u64,
    ) -> Result<Redeemed, CallbackError> {
        let state = returned.state.as_bytes();
        if !bool::from(state.ct_eq(self.state.as_bytes())) {
            return Err(CallbackError::State);
        }
        if returned
            .iss
            .is_some_and(|iss| issuer.is_empty() || iss != issuer)
        {
            return Err(CallbackError::Issuer);
        }
        let from_the_future = self.created_at > now.saturating_add(LEEWAY_SECS);
        if from_the_future || now.saturating_sub(self.created_at) >= ATTEMPT_LIFETIME_SECS {
            return Err(CallbackError::Expired);
        }
        Ok(Redeemed {
            verifier: self.verifier,
            nonce: self.nonce,
            created_at: self.created_at,
        })
    }
}

impl fmt::Debug for Attempt {
    /// The time only: no secret reaches a log line through `{:?}`.
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Attempt")
            .field("created_at", &self.created_at)
            .finish()
    }
}

/// What the callback carried that the record judges: the `state` parameter and the `iss` parameter when there was one.
#[derive(Debug, Clone, Copy)]
pub struct Returned<'a> {
    pub state: &'a str,
    pub iss: Option<&'a str>,
}

/// An attempt that the callback proved: the verifier for the token request and the nonce the ID token must carry.
pub struct Redeemed {
    verifier: Verifier,
    nonce: String,
    created_at: u64,
}

impl Redeemed {
    /// The code verifier, for the token request.
    pub fn verifier(&self) -> &Verifier {
        &self.verifier
    }
    /// The nonce the ID token must carry.
    pub fn nonce(&self) -> &str {
        &self.nonce
    }
    /// When the attempt was made, in seconds: an ID token cannot have been issued before it.
    pub fn created_at(&self) -> u64 {
        self.created_at
    }
}

impl fmt::Debug for Redeemed {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Redeemed")
            .field("created_at", &self.created_at)
            .finish()
    }
}

/// Why an attempt cannot be made or read back.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AttemptError {
    /// The bytes cannot be random: a chunk of one repeated byte, or two chunks equal.
    WeakEntropy,
    /// A stored part is not in the shape an attempt is made in, or two parts are alike.
    BadRecord,
}

impl AttemptError {
    /// A stable code for a log line; the same text as `Display`.
    pub fn code(&self) -> &'static str {
        match self {
            AttemptError::WeakEntropy => "entropy_weak",
            AttemptError::BadRecord => "attempt_record_invalid",
        }
    }
}

/// Why a callback is refused.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CallbackError {
    /// The `state` is not the one sent.
    State,
    /// The response names an issuer that is not the configured one.
    Issuer,
    /// The record is 10 minutes old or more, or was made ahead of the clock by more than the leeway.
    Expired,
}

impl CallbackError {
    /// A stable code for a log line; the same text as `Display`.
    pub fn code(&self) -> &'static str {
        match self {
            CallbackError::State => "state_mismatch",
            CallbackError::Issuer => "issuer_mismatch",
            CallbackError::Expired => "attempt_expired",
        }
    }
    /// The `login_error` of the page the person is sent back to (ADR-0022: eight stable codes, no detail).
    pub fn login_error(&self) -> &'static str {
        match self {
            CallbackError::State => "state",
            CallbackError::Issuer => "issuer",
            CallbackError::Expired => "expired",
        }
    }
}

text_of_code!(AttemptError, CallbackError);
