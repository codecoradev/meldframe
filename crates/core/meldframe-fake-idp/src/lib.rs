//! A stand-in for the identity provider (Gatehouse) for tests and development (ADR-0022, slice 9): discovery, a key
//! set that rotates, `/authorize` (it signs a scripted person in), `/token` (the code grant with PKCE S256 and the
//! refresh grant), `/end-session` with the back-channel logout it delivers, the grant revoke endpoint, and a switch for
//! each failure. `tests/conformance.rs` holds the conformance list, and `cargo xtask deps-check` keeps the crate out of a
//! product.
//!
//! [`FakeIdp::start`] listens on `127.0.0.1` and nowhere else, on a port the system picks; the address is not a setting.
//! It signs with two fixed test keys that secure nothing ([`Key`]), which are the fixtures of `meldframe-oidc`. It is a
//! crate of kind `tool` and a library whose one binary is `meldframe-fake-idp-serve` (`src/serve.rs`, which runs it as a
//! process for `just dev-signin` and the browser check): "for tests and development" means a dev-dependency of the tests of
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
//! `typ` `at+jwt` and the claims `sub`, `azp` (no `client_id`), `sid`, `scope` and an `aud` that lists the resource and the
//! userinfo endpoint, and no `jti`, an ID token has `typ` `JWT`; the key set
//! is served with `Cache-Control: public, max-age=3600`. The revoke endpoint is modelled on Gatehouse's own route, read
//! from its source and not run (`src/revoke.rs` of this crate): `POST /api/internal/oauth/grants/revoke` at the origin,
//! `client_secret_basic` by a client with `may_revoke_grants`, `401 invalid_client` and `403 forbidden`, `{user_sub,
//! client_id}` in and `revoked: true|false` out; the exact two members and the `413` over 16 KiB are the fake's, stricter
//! than the real route.
//!
//! What it does not do, so that a test does not lean on it:
//!
//! - A refresh token or a code that is used a second time is refused as `invalid_grant` and nothing more: the family
//!   of tokens it came from is not revoked, as a provider that detects reuse would do.
//! - `client_secret_basic` is read as the bytes the header holds: the id and the secret are not decoded from form
//!   encoding (RFC 6749 section 2.3.1), and a `client_id` in the body is not compared with the one in the header.
//! - An `id_token_hint` at end-session is read for its `aud` and `sid` and its signature is not checked.
//! - Discovery is answered `no-store`, so a verifier's cache of the discovery document is not exercised (the key set is
//!   the one answer that is cacheable).
//! - End-session delivers its back-channel tokens one client after another, each with a limit of 3 seconds, so a
//!   sign-out that ends several sign-ins of clients that do not answer takes that long for each.
//! - Signing out leaves refresh tokens, and so agent grants, alone (the ADR's working default, owner question 9 is
//!   open), and there is no switch for the opposite behaviour.
//! - `Debug` of a [`Client`] prints its secret; the secrets of a test are made up and no real one belongs here.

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
