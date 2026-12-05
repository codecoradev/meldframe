//! Offline verification of the JWTs Gatehouse issues (ADR-0022, slice 5a): the key set, RS256 for RSA keys of 2,048 to
//! 4,096 bits, the header rules, the signature and the claims every token of the issuer carries.
//!
//! The entry is [`verify`]: a token, a [`Jwks`], an [`Accept`] (the size and `typ` the caller takes) and an [`Expect`]
//! (the issuer, the audience, the clock and the longest life) in, a [`Verified`] (the `kid` and the [`Claims`]) out or a
//! [`VerifyError`] that names the rule and repeats nothing the token said. It is [`verify_signature`] (a [`Signed`]: the
//! `kid` and the payload bytes, unread, which outside the crate only that function can make) and then the claim checks, which are private
//! to the crate so that no claim is read from a token whose signature was not checked. [`verify_signature`] stays
//! public for a caller that needs the signature alone. The key comes only from the key set, by `kid`; the algorithm is
//! `RS256` and nothing else; a header that carries or points to a key is refused; a repeated member name is refused at
//! any depth; and the payload is not read before the signature is good. `iss`, `aud`, `exp` and `iat` are required,
//! `nbf` and `sub` are checked when present, times are whole seconds with a leeway of 60, and the claims of one kind of
//! token alone (`scope`, `client_id`, `azp`, `nonce`, `events`, `jti`) are read by the slices of that kind from
//! [`Claims::get`]. For an access token and an ID token `typ` absent or `JWT` is accepted, so a token of one kind is told
//! from another by `aud` and by those claims and not by `typ` alone; a logout token must carry `typ` `logout+jwt`
//! ([`Accept::logout_token`]), and its claims as well.
//!
//! The login flow (ADR-0022, slice 5b) is the other half: [`Attempt`] (state, nonce and PKCE verifier made from 96 bytes
//! the caller drew, and checked when the person comes back: the state, the issuer when the response names one, the age),
//! [`authorize_url`] (the URL the browser is sent to, every value percent-encoded and both addresses held to a plain
//! shape), the [`Verifier`] and its S256 challenge, and [`verify_id_token`] (the ID token the code exchange returns:
//! no `events`, the nonce of the attempt, `azp`, `sub`, `sid` and an `iat` not before the attempt).
//!
//! The agent side (ADR-0022, slice 6): [`scope_words`] (the `scope` text of an access token, in
//! the grammar of RFC 6749), [`TierSet`] (the three risk tiers and the wire words that carry them) and [`Resource`]
//! (the resource identifier an access token's `aud` must hold), and [`verify_access_token`] (the credential of an agent:
//! the checks of [`verify`] and then the claims only an access token carries, in a fixed order, with the tiers the token
//! names narrowed to the cap of its grant), [`metadata_document`] (the RFC 9728 document that tells a client which
//! authorization server to ask), [`Challenge`] (the `WWW-Authenticate` value of a refused call, from fixed texts) and
//! [`verify_logout_token`] (the back-channel logout token: its `typ`, `events`, `aud` and the rest, in a fixed order) and
//! [`ReplaySet`] (a bounded set of the `jti` values taken, which makes a [`LogoutToken`] into the [`AcceptedLogout`] that
//! says whose sessions to end, once).
//!
//! Portable: no I/O, no clock (the caller says what time it is), no async runtime, no randomness (the caller hands over
//! the bytes of an attempt). Only public keys are used. The `rsa` crate carries RUSTSEC-2023-0071 (a timing side channel
//! of private-key operations); verifying with a public key does no such operation, and the entry of `deny.toml` says so.
//! The tests sign with fixed test keys made by `scripts/make-oidc-test-keys.sh`; they are fixtures and secure nothing.

mod access;
mod authorize;
mod challenge;
mod claims;
mod code;
mod header;
mod id_token;
mod json;
mod jti;
mod jwks;
mod login;
mod logout;
mod metadata;
mod pkce;
mod replay;
#[cfg(test)]
mod replay_tests;
mod resource;
mod scope;
mod signed;
mod verify;

pub use access::{AccessError, AccessRules, AccessToken, TierMode, verify_access_token};
pub use authorize::{
    AuthorizeError, AuthorizeRequest, authorize_url, plain_address, plain_client_id,
};
pub use json::object as strict_object;

pub use challenge::{
    Challenge, ChallengeError, INSUFFICIENT_SCOPE_DESCRIPTION, INVALID_TOKEN_DESCRIPTION, quoted,
};
pub use claims::{Claims, ConfigError, Expect, LEEWAY_SECS, MAX_LIFETIME_SECS};
pub use id_token::{
    IdToken, IdTokenError, IdTokenRules, MAX_ID_TOKEN_LIFETIME_SECS, verify_id_token,
};
pub use jti::{JtiError, MAX_JTI};
pub use jwks::{Jwks, JwksError, Lookup, MAX_JWKS_BYTES, MAX_KEYS, PublicKey};
pub use login::{ATTEMPT_LIFETIME_SECS, Attempt, AttemptError, CallbackError, Redeemed, Returned};
pub use logout::{
    BACKCHANNEL_LOGOUT_EVENT, LogoutError, LogoutRules, LogoutToken, MAX_LOGOUT_LIFETIME_SECS,
    verify_logout_token,
};
pub use metadata::{MetadataError, metadata_document};
pub use pkce::{PKCE_METHOD, PkceError, Verifier};
pub use replay::{
    AcceptedLogout, MAX_REPLAY_ENTRIES, MAX_REPLAY_KEEP_SECS, Refused, ReplayError, ReplaySet,
};
pub use resource::{METADATA_ROOT_PATH, Resource, ResourceError};
pub use scope::{
    MAX_SCOPE_BYTES, MAX_SCOPES, SCOPE_CHANGE, SCOPE_DELETE, SCOPE_READ, ScopeError, TierSet,
    scope_words,
};
pub use signed::Signed;
pub use verify::{
    Accept, MAX_ACCESS_TOKEN, MAX_ID_TOKEN, Verified, VerifyError, verify, verify_signature,
};
