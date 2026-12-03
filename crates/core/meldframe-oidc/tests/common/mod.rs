//! Keys and a token builder for the hostile corpus. The keys are the fixed test fixtures of `tests/fixtures`
//! (made once by `scripts/make-oidc-test-keys.sh`; secure nothing). A token is built from the header and the payload as
//! JSON values, or from raw bytes when a case needs text that is not JSON.
#![allow(dead_code)]

use base64::Engine as _;
use base64::engine::general_purpose::URL_SAFE_NO_PAD as B64;
use meldframe_oidc::{Accept, Jwks, Signed, VerifyError};
use rsa::pkcs1v15::SigningKey;
use rsa::pkcs8::DecodePrivateKey;
use rsa::signature::{SignatureEncoding, Signer};
use rsa::traits::PublicKeyParts;
use rsa::{RsaPrivateKey, sha2};
use serde_json::{Value, json};
use std::sync::OnceLock;

const NOW: u64 = 1_800_000_000;

pub struct TestKey {
    pub kid: &'static str,
    pub private: RsaPrivateKey,
}

fn load(kid: &'static str, pem: &str) -> TestKey {
    let pem = &pem[pem.find("-----BEGIN").expect("a PEM block")..];
    TestKey {
        kid,
        private: RsaPrivateKey::from_pkcs8_pem(pem).expect("a PKCS#8 test key"),
    }
}

// Parsing a key is slow in a debug build, so each is read once for the whole test binary.
pub fn key_a() -> &'static TestKey {
    static KEY: OnceLock<TestKey> = OnceLock::new();
    KEY.get_or_init(|| load("kid-a", include_str!("../fixtures/key-a.pem")))
}
pub fn key_b() -> &'static TestKey {
    static KEY: OnceLock<TestKey> = OnceLock::new();
    KEY.get_or_init(|| load("kid-b", include_str!("../fixtures/key-b.pem")))
}
pub fn key_c() -> &'static TestKey {
    static KEY: OnceLock<TestKey> = OnceLock::new();
    KEY.get_or_init(|| load("kid-c", include_str!("../fixtures/key-c.pem")))
}

pub fn b64(bytes: &[u8]) -> String {
    B64.encode(bytes)
}

impl TestKey {
    /// The public half as a JWK, the way a provider publishes it.
    pub fn jwk(&self) -> Value {
        let public = self.private.to_public_key();
        json!({"kty": "RSA", "kid": self.kid, "use": "sig", "alg": "RS256",
               "n": b64(&public.n().to_bytes_be()), "e": b64(&public.e().to_bytes_be())})
    }
    pub fn sign(&self, input: &str) -> Vec<u8> {
        SigningKey::<sha2::Sha256>::new(self.private.clone())
            .sign(input.as_bytes())
            .to_vec()
    }
    /// A signature with the wrong digest (RS384), which a verifier pinned to RS256 must not take.
    pub fn sign_sha384(&self, input: &str) -> Vec<u8> {
        SigningKey::<sha2::Sha384>::new(self.private.clone())
            .sign(input.as_bytes())
            .to_vec()
    }
}

/// A JSON value as a token segment.
pub fn seg(value: &Value) -> String {
    b64(value.to_string().as_bytes())
}

pub fn jwks_json(keys: &[Value]) -> Vec<u8> {
    json!({ "keys": keys }).to_string().into_bytes()
}

pub fn jwks_of(keys: &[&TestKey]) -> Jwks {
    let keys: Vec<Value> = keys.iter().map(|k| k.jwk()).collect();
    Jwks::parse(&jwks_json(&keys)).expect("a good key set")
}

pub fn header_of(key: &TestKey) -> Value {
    json!({"alg": "RS256", "typ": "at+jwt", "kid": key.kid})
}

/// A payload like an access token's. Nothing here reads it: a token is good or not by its header and signature.
pub fn claims() -> Value {
    json!({"iss": "https://gatehouse.example", "aud": "https://meldframe.example/mcp", "sub": "gh_subject",
           "iat": NOW - 10, "exp": NOW + 3590, "jti": "j1", "scope": "openid offline_access"})
}

/// A token signed over the given header and payload bytes with `key`.
pub fn token_raw(key: &TestKey, header: &[u8], payload: &[u8]) -> String {
    let input = format!("{}.{}", b64(header), b64(payload));
    format!("{input}.{}", b64(&key.sign(&input)))
}

pub fn token(key: &TestKey, header: &Value, payload: &Value) -> String {
    token_raw(
        key,
        header.to_string().as_bytes(),
        payload.to_string().as_bytes(),
    )
}

/// The good token of `key`: the one every case mutates.
pub fn good(key: &TestKey) -> String {
    token(key, &header_of(key), &claims())
}

pub fn verify(token: &str, jwks: &Jwks) -> Result<Signed, VerifyError> {
    meldframe_oidc::verify_signature(token, jwks, &Accept::access_token())
}

/// What a case expects: the refusal, with the signature good so that only the rule under test can refuse it.
pub fn refused(key: &TestKey, header: &Value, payload: &Value) -> VerifyError {
    let jwks = jwks_of(&[key]);
    verify(&token(key, header, payload), &jwks).expect_err("the token must be refused")
}

/// A number of exactly `bits` bits, odd and with the top bit set: a modulus that is refused is never signed with.
pub fn odd_modulus(bits: usize) -> Vec<u8> {
    let mut bytes = vec![0xa5; bits.div_ceil(8)];
    let spare = bytes.len() * 8 - bits;
    bytes[0] = (0xff >> spare) & 0xd5 | (0x80 >> spare);
    *bytes.last_mut().unwrap() |= 1;
    bytes
}
