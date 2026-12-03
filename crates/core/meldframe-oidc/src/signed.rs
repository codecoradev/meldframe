//! The proof that a token's signature was checked: a [`Signed`], which carries the `kid` and the payload, unread.

use std::fmt;

/// A token whose signature is good: the `kid` of the key that verified it and its payload, still unread bytes.
///
/// Outside the crate only [`crate::verify_signature`] makes one (the fields are private; inside it, only `verify.rs` calls
/// `Signed::new`, which a test scans for), so holding a `Signed` is the proof of a good signature
/// and the claim checks can ask for nothing less. The payload must only be read through the strict JSON reader of this
/// crate (no repeated member name); a plain `serde_json::from_slice` keeps the last of two members with one name.
/// `verify_signature` judges the header, its `typ` included (by the [`crate::Accept`] it is given: a logout token's `typ`
/// is required), and then drops it.
pub struct Signed {
    kid: String,
    payload: Vec<u8>,
}

impl Signed {
    /// Made by `verify_signature` after the signature is good, and called from `verify.rs` only (`tests/signed_scan.rs`).
    pub(crate) fn new(kid: String, payload: Vec<u8>) -> Self {
        Signed { kid, payload }
    }

    /// The `kid` of the key that verified the token.
    pub fn kid(&self) -> &str {
        &self.kid
    }
    /// The payload bytes as signed, unread.
    pub fn payload(&self) -> &[u8] {
        &self.payload
    }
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
