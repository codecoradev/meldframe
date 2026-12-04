//! A stand-in for the identity provider (Gatehouse) for tests and development (ADR-0022, slice 9): discovery, a key
//! set that rotates, `/authorize` (it signs a scripted person in), `/token` (the code grant with PKCE S256 and the
//! refresh grant), `/end-session` with the back-channel logout it delivers, the grant revoke endpoint, and a switch for
//! each failure. `tests/conformance.rs` holds the conformance list, and `cargo xtask deps-check` keeps the crate out of a
//! product.
//!
//! [`FakeIdp::start`] listens on `127.0.0.1` and nowhere else, on a port the system picks; the address is not a setting.
//! It signs with two fixed test keys that secure nothing ([`Key`]), which are the fixtures of `meldframe-oidc`. It is a
//! crate of kind `tool` and a library with no binary: "for tests and development" means a dev-dependency of the tests of
//! other crates, nothing in a product depends on it, and no binary of a release build holds it. The tokens it
//! writes are for the rules of `meldframe-oidc` to judge, and its own tests do that: a good token verifies, and each
//! [`Fault`] makes a verifier refuse what it writes, for the rule it is meant to break.
//!
//! End-session is the fake's own design too: it ends the sign-ins of the scripted person, or only the one an
//! `id_token_hint` names (a hint is trusted for its `sid` and not checked for a signature), delivers a back-channel
//! logout token to each ended sign-in's client that has an address, and leaves every refresh token alone.
//!
//! What it models is what the ADR assumes of Gatehouse and could not confirm, so each choice is the fake's and not
//! evidence of what Gatehouse does (M2 S0 confirms them against a running instance): a client that sends `resource`
//! gets a JWT access token for that resource and one that does not gets an opaque token; an authorization response
//! carries `iss`; a request without `openid` is served; a refresh token is used once and replaced; an access token has
//! `typ` `at+jwt` and the claims `sub`, `client_id`, `sid`, `scope` and `jti`, an ID token has `typ` `JWT`; the key set
//! is served with `Cache-Control: public, max-age=3600`. The revoke endpoint is only partly the ADR's: the ADR gives
//! `{user_sub, client_id}` in and `revoked: true|false` out, and the fake adds its path, `client_secret_basic` by a
//! client with `may_revoke_grants`, `401` and `403`, a body of exactly those two members, `415` and `413` (all of
//! these are the fake's inventions, which M2 S0 confirms or replaces).

mod client;
mod control;
mod endsession;
mod flow;
mod keys;
mod reply;
mod revoke;
mod routes;
mod server;
mod state;
mod strict;
mod tokens;

pub use client::{ClientError, MAX_REPLY, Reply, request};
pub use control::Control;
pub use keys::Key;
pub use server::FakeIdp;
pub use state::{Client, Clock, Delivery, Fault, Person, Settings};
