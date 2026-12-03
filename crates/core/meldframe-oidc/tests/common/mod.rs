//! Keys and a token builder for the hostile corpus. The keys are the fixed test fixtures of `tests/fixtures`
//! (made once by `scripts/make-oidc-test-keys.sh`; secure nothing). A token is built from the header and the payload as
//! JSON values, or from raw bytes when a case needs text that is not JSON.
#![allow(dead_code)]

use base64::Engine as _;
use base64::engine::general_purpose::URL_SAFE_NO_PAD as B64;
use meldframe_oidc::{Accept, Expect, Jwks, Signed, Verified, VerifyError};
use rsa::pkcs1v15::SigningKey;
use rsa::pkcs8::DecodePrivateKey;
use rsa::signature::{SignatureEncoding, Signer};
use rsa::traits::PublicKeyParts;
use rsa::{RsaPrivateKey, sha2};
use serde_json::{Value, json};
use std::sync::OnceLock;

/// The clock of the tests: the verifier never reads one, the caller says what time it is.
pub const NOW: u64 = 1_800_000_000;
pub const ISS: &str = "https://gatehouse.example";
pub const AUD: &str = "https://meldframe.example/mcp";
/// The cap of an access token in ADR-0022: 24 hours.
pub const DAY: u64 = 24 * 3600;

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

/// A payload like an access token's. The signature tests do not read it; the claim tests change one member at a time.
pub fn claims() -> Value {
    json!({"iss": ISS, "aud": AUD, "sub": "gh_subject",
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

/// What the tests expect of a token: the issuer and audience above, at `NOW`, a life of at most a day.
pub fn expect() -> Expect<'static> {
    Expect::new(ISS, AUD, NOW, DAY).expect("a setting that is filled in")
}

/// The whole check, the signature and then the claims.
pub fn verify_all(token: &str, jwks: &Jwks) -> Result<Verified, VerifyError> {
    meldframe_oidc::verify(token, jwks, &Accept::access_token(), &expect())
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

/// The last second of year 9999, the latest time any claim may name.
pub const END_OF_9999: u64 = 253_402_300_799;

/// The good claims, changed by `change`.
pub fn with(change: impl FnOnce(&mut serde_json::Map<String, Value>)) -> Value {
    let mut payload = claims();
    change(payload.as_object_mut().unwrap());
    payload
}

/// The good claims with one member set.
pub fn set(name: &'static str, value: Value) -> Value {
    with(|c| _ = c.insert(name.into(), value))
}

/// The good claims with one member left out.
pub fn drop_claim(name: &'static str) -> Value {
    with(|c| _ = c.remove(name))
}

/// The result of the whole check of a token signed by `key_a` over `payload`, whatever it says.
pub fn outcome(payload: &Value) -> Result<(), VerifyError> {
    let a = key_a();
    verify_all(&token(a, &header_of(a), payload), &jwks_of(&[a])).map(|_| ())
}

/// A payload as written text, for what `serde_json::Value` cannot say: a number as written, a name twice.
pub fn raw_outcome(payload: &[u8]) -> Result<(), VerifyError> {
    let a = key_a();
    let header = header_of(a).to_string();
    verify_all(&token_raw(a, header.as_bytes(), payload), &jwks_of(&[a])).map(|_| ())
}

/// The payload text with `members` after the issuer, the audience and the times of the good token.
pub fn text_with(members: &str) -> String {
    format!(
        r#"{{"iss":"{ISS}","aud":"{AUD}","iat":{},"exp":{}{members}}}"#,
        NOW - 10,
        NOW + 3590
    )
}

/// The token judged at a given time of the clock, with the issuer, the audience and the cap of the tests.
pub fn outcome_at(now: u64, payload: &Value) -> Result<(), VerifyError> {
    let a = key_a();
    let t = token(a, &header_of(a), payload);
    let expect = Expect::new(ISS, AUD, now, DAY).expect("a setting that is filled in");
    meldframe_oidc::verify(&t, &jwks_of(&[a]), &Accept::access_token(), &expect).map(|_| ())
}

/// The good claims with `iat` and `exp` set.
pub fn times(iat: u64, exp: u64) -> Value {
    with(|c| {
        c.insert("iat".into(), json!(iat));
        c.insert("exp".into(), json!(exp));
    })
}

/// The payload text of the good token with one time claim (`exp`, `iat` or `nbf`) written as `written`, a number as the
/// sender spelt it, which a JSON value cannot say.
pub fn time_text(name: &str, written: &str) -> String {
    let spell = |claim: &str, good: u64| match name == claim {
        true => written.to_string(),
        false => good.to_string(),
    };
    let nbf = match name == "nbf" {
        true => format!(r#","nbf":{written}"#),
        false => String::new(),
    };
    format!(
        r#"{{"iss":"{ISS}","aud":"{AUD}","iat":{},"exp":{}{nbf}}}"#,
        spell("iat", NOW - 10),
        spell("exp", NOW + 3590)
    )
}

pub mod access;
pub mod id;
pub mod login;
pub mod logout;
