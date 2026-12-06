//! The randomness of a sign-in, injected.
//!
//! The state, the nonce and the verifier of a login, the value of a cookie and the ids of a new person all come from
//! one [`Entropy`], so that a test makes them the same on every run and the server makes them from the operating
//! system. Nothing here decides whether a draw is good enough: the types that take the bytes refuse the ones that
//! cannot be random (`Attempt::begin`, `AttemptSecret::from_entropy`, `SessionSecret::from_entropy`), and a source that
//! cannot give bytes at all is an [`EntropyError`]; either one makes the route answer `unavailable` and write nothing.

use std::fmt;

/// A source of random bytes.
pub trait Entropy: Send + Sync + fmt::Debug {
    /// Fills `out` with random bytes, or says it cannot. A source that cannot must not hand back a fixed pattern.
    fn fill(&self, out: &mut [u8]) -> Result<(), EntropyError>;
}

/// The source could not give random bytes.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct EntropyError;

impl fmt::Display for EntropyError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("the entropy source gave no bytes")
    }
}

impl std::error::Error for EntropyError {}

/// The operating system's random bytes (`getrandom`).
#[derive(Debug, Clone, Copy, Default)]
pub struct OsEntropy;

impl Entropy for OsEntropy {
    fn fill(&self, out: &mut [u8]) -> Result<(), EntropyError> {
        getrandom::fill(out).map_err(|_| EntropyError)
    }
}

/// `N` bytes from `source`.
pub(crate) fn draw<const N: usize>(source: &dyn Entropy) -> Result<[u8; N], EntropyError> {
    let mut bytes = [0u8; N];
    source.fill(&mut bytes)?;
    Ok(bytes)
}
