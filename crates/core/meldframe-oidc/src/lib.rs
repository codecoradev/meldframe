//! Offline verification of the JWTs Gatehouse issues (ADR-0022, slice 5a-1): the key set, RS256 for RSA keys of 2,048 to
//! 4,096 bits, the header rules and the signature. The claim checks are slice 5a-2.
//!
//! The one entry is [`verify_signature`]: a token, a [`Jwks`] and an [`Accept`] (the size and `typ` the caller takes) in,
//! a [`Signed`] (the `kid` and the payload bytes, unread) out or a [`VerifyError`] that names the rule. The key comes
//! only from the key set, by `kid`; the algorithm is `RS256` and nothing else; a header that carries or points to a key
//! is refused; a repeated member name is refused at any depth; and the payload is not read before the signature is good.
//!
//! Portable: no I/O, no clock, no async runtime, no randomness. Only public keys are used. The `rsa` crate carries
//! RUSTSEC-2023-0071 (a timing side channel of private-key operations); verifying with a public key does no such
//! operation, and the entry of `deny.toml` says so. The tests sign with fixed test keys made by
//! `scripts/make-oidc-test-keys.sh`; they are fixtures and secure nothing.

mod header;
mod json;
mod jwks;
mod verify;

pub use jwks::{Jwks, JwksError, Lookup, MAX_JWKS_BYTES, MAX_KEYS, PublicKey};
pub use verify::{Accept, MAX_ACCESS_TOKEN, MAX_ID_TOKEN, Signed, VerifyError, verify_signature};
