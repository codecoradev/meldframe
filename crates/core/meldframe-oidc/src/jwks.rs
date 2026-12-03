//! The key set (JWKS) of the issuer: which keys a token may be checked with, and which are refused.
//!
//! A key is usable only when every rule holds: type `RSA`, a modulus of 2,048 to 4,096 bits (counted as the bits of the
//! number, not the length of its text), an odd modulus, an odd public exponent from 65,537 to 2^32 - 1 (a small exponent
//! such as 3 is how signatures were forged against sloppy verifiers), `use` `sig` and `alg` `RS256` when present,
//! `key_ops` with `verify` when present, no private member, and canonical base64url numbers (no padding, no leading
//! zero byte). A key the rules refuse stays in the set as refused: a token that names it is answered as a refused
//! key, not as an unknown `kid`, which would send the caller to fetch the set again for nothing.
//!
//! A document is refused whole when it is not JSON, is not one object with a `keys` array of objects, repeats a member
//! name, holds more than 16 keys or 64 KiB, or names one `kid` twice (neither key may then be picked). A key that has
//! no usable `kid` is not kept, because no token can name it.

use crate::json;
use base64::Engine as _;
use base64::engine::general_purpose::URL_SAFE_NO_PAD as B64;
use rsa::pkcs1v15::{Signature, VerifyingKey};
use rsa::sha2::Sha256;
use rsa::signature::Verifier;
use rsa::{BigUint, RsaPublicKey};
use serde_json::{Map, Value};
use std::fmt;

/// The most bytes of a key set document (ADR-0022: every Gatehouse response is read with a limit of 64 KiB).
pub const MAX_JWKS_BYTES: usize = 64 * 1024;
/// The most keys in a key set.
pub const MAX_KEYS: usize = 16;
/// The longest `kid`, in bytes.
pub(crate) const MAX_KID: usize = 256;

const MIN_BITS: usize = 2048;
const MAX_BITS: usize = 4096;
const MIN_EXPONENT: u32 = 65_537;
const PRIVATE_MEMBERS: [&str; 7] = ["d", "p", "q", "dp", "dq", "qi", "oth"];

/// Why a key set document is refused whole. A key that breaks a rule is not an error: it is kept as refused.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum JwksError {
    /// More than [`MAX_JWKS_BYTES`] bytes.
    TooLarge,
    /// Not JSON, not UTF-8, not one object with a `keys` array of objects, or a member name twice.
    Malformed,
    /// More than [`MAX_KEYS`] keys.
    TooManyKeys,
    /// Two keys with one `kid`.
    DuplicateKid,
}

/// An RSA public key that passed every rule. It can verify and do nothing else; its numbers are not shown.
pub struct PublicKey {
    key: VerifyingKey<Sha256>,
    bits: usize,
}

impl fmt::Debug for PublicKey {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("PublicKey")
            .field("bits", &self.bits)
            .finish()
    }
}

impl PublicKey {
    /// Whether `signature` is a valid RSASSA-PKCS1-v1_5 signature with SHA-256 over `message`.
    pub(crate) fn verify(&self, message: &[u8], signature: &[u8]) -> bool {
        Signature::try_from(signature).is_ok_and(|s| self.key.verify(message, &s).is_ok())
    }
}

/// What a `kid` is in a key set.
#[derive(Debug)]
pub enum Lookup<'a> {
    /// A usable key.
    Found(&'a PublicKey),
    /// A key the rules refuse: the token is refused, and fetching the set again would not change that.
    Refused,
    /// No such `kid`: the one answer for which a caller may fetch the set again (at most once a minute).
    Unknown,
}

/// A parsed key set.
#[derive(Debug)]
pub struct Jwks {
    keys: Vec<(String, Option<PublicKey>)>,
}

impl Jwks {
    /// Parses a key set document.
    pub fn parse(bytes: &[u8]) -> Result<Jwks, JwksError> {
        if bytes.len() > MAX_JWKS_BYTES {
            return Err(JwksError::TooLarge);
        }
        let document = json::object(bytes).ok_or(JwksError::Malformed)?;
        let list = document
            .get("keys")
            .and_then(Value::as_array)
            .ok_or(JwksError::Malformed)?;
        if list.len() > MAX_KEYS {
            return Err(JwksError::TooManyKeys);
        }
        let mut keys: Vec<(String, Option<PublicKey>)> = Vec::new();
        for entry in list {
            let member = entry.as_object().ok_or(JwksError::Malformed)?;
            let kid = member
                .get("kid")
                .and_then(Value::as_str)
                .filter(|k| !k.is_empty() && k.len() <= MAX_KID);
            let Some(kid) = kid else { continue };
            if keys.iter().any(|(known, _)| known == kid) {
                return Err(JwksError::DuplicateKid);
            }
            keys.push((kid.to_owned(), read_key(member)));
        }
        Ok(Jwks { keys })
    }

    /// The key a `kid` names.
    pub fn get(&self, kid: &str) -> Lookup<'_> {
        match self.keys.iter().find(|(known, _)| known == kid) {
            Some((_, Some(key))) => Lookup::Found(key),
            Some((_, None)) => Lookup::Refused,
            None => Lookup::Unknown,
        }
    }

    /// The keys kept, usable or refused.
    pub fn len(&self) -> usize {
        self.keys.len()
    }

    /// Whether no key is kept.
    pub fn is_empty(&self) -> bool {
        self.keys.is_empty()
    }

    /// The keys a token can be checked with.
    pub fn usable(&self) -> usize {
        self.keys.iter().filter(|(_, key)| key.is_some()).count()
    }
}

/// The key, or `None` when a rule refuses it.
fn read_key(member: &Map<String, Value>) -> Option<PublicKey> {
    let is = |name: &str, want: &str| member.get(name).is_none_or(|v| v.as_str() == Some(want));
    let verifies = member.get("key_ops").is_none_or(|ops| {
        ops.as_array()
            .is_some_and(|ops| ops.iter().any(|op| op.as_str() == Some("verify")))
    });
    if member.get("kty").and_then(Value::as_str) != Some("RSA")
        || !is("use", "sig")
        || !is("alg", "RS256")
        || !verifies
        || PRIVATE_MEMBERS
            .iter()
            .any(|name| member.contains_key(*name))
    {
        return None;
    }
    let n = number(member.get("n"))?;
    let e = number(member.get("e"))?;
    let bits = (n.len() - 1) * 8 + (8 - n[0].leading_zeros() as usize);
    if e.len() > 4 {
        return None;
    }
    let exponent = e
        .iter()
        .fold(0u32, |sum, byte| (sum << 8) | u32::from(*byte));
    if !(MIN_BITS..=MAX_BITS).contains(&bits)
        || n[n.len() - 1] & 1 == 0
        || exponent < MIN_EXPONENT
        || exponent & 1 == 0
    {
        return None;
    }
    let public = RsaPublicKey::new(BigUint::from_bytes_be(&n), BigUint::from_bytes_be(&e)).ok()?;
    Some(PublicKey {
        key: VerifyingKey::new(public),
        bits,
    })
}

/// The bytes of a base64url number in its shortest form, or `None`.
fn number(value: Option<&Value>) -> Option<Vec<u8>> {
    let bytes = B64.decode(value?.as_str()?).ok()?;
    (*bytes.first()? != 0).then_some(bytes)
}
