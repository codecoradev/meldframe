//! The signing keys: two fixed test keys, the fixtures of `meldframe-oidc`, and what is published of them.
//!
//! The keys are read from the files the tests of `meldframe-oidc` sign with (`tests/fixtures/key-a.pem` and
//! `key-b.pem`, made once by `scripts/make-oidc-test-keys.sh`; each file says it is a fixture and protects nothing),
//! so there is one copy of each and no key is ever made here. A real key never goes in this crate.

use base64::Engine as _;
use base64::engine::general_purpose::URL_SAFE_NO_PAD as B64;
use rsa::pkcs1v15::SigningKey;
use rsa::pkcs8::DecodePrivateKey;
use rsa::signature::{SignatureEncoding, Signer};
use rsa::traits::PublicKeyParts;
use rsa::{RsaPrivateKey, sha2};
use serde_json::{Value, json};
use std::sync::OnceLock;

/// One of the two test keys. A rotation moves from `A` to `B`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Key {
    A,
    B,
}

impl Key {
    /// The `kid` the key is published and signs under.
    pub fn kid(self) -> &'static str {
        match self {
            Key::A => "fake-key-a",
            Key::B => "fake-key-b",
        }
    }

    // Reading a key is slow in a debug build, so each is read once for the process.
    fn private(self) -> &'static RsaPrivateKey {
        static A: OnceLock<RsaPrivateKey> = OnceLock::new();
        static B: OnceLock<RsaPrivateKey> = OnceLock::new();
        let (cell, pem) = match self {
            Key::A => (
                &A,
                include_str!("../../meldframe-oidc/tests/fixtures/key-a.pem"),
            ),
            Key::B => (
                &B,
                include_str!("../../meldframe-oidc/tests/fixtures/key-b.pem"),
            ),
        };
        cell.get_or_init(|| {
            let start = pem.find("-----BEGIN").expect("a PEM block in the fixture");
            RsaPrivateKey::from_pkcs8_pem(&pem[start..]).expect("a PKCS#8 test key")
        })
    }

    /// The public half as a JWK, the way a provider publishes it.
    pub fn jwk(self) -> Value {
        let public = self.private().to_public_key();
        json!({"kty": "RSA", "kid": self.kid(), "use": "sig", "alg": "RS256",
               "n": B64.encode(public.n().to_bytes_be()), "e": B64.encode(public.e().to_bytes_be())})
    }

    /// An RS256 signature over `input`.
    pub(crate) fn sign(self, input: &str) -> Vec<u8> {
        SigningKey::<sha2::Sha256>::new(self.private().clone())
            .sign(input.as_bytes())
            .to_vec()
    }
}

/// The key set document of the keys in `published`.
pub(crate) fn jwks(published: &[Key]) -> Value {
    json!({ "keys": published.iter().map(|k| k.jwk()).collect::<Vec<_>>() })
}
