//! The assembly of sign-in and agent grants for the server (ADR-0022, slice 13a). Every piece was built and tested in
//! its own crate; this crate is the one place they are put together, so `apps/server` calls one function and the tests
//! of the assembly run the same code.
//!
//! - [`Config`]: what the operator tells the server (`MELDFRAME_PUBLIC_ORIGIN`, `MELDFRAME_OIDC_ISSUER`,
//!   `MELDFRAME_OIDC_CLIENT_ID`, the secret, `MELDFRAME_SIGNUP`), read once at start, a half configuration refused.
//! - [`wire`], [`wire_memory`] and [`wire_postgres`]: one identity store and one auth log behind the sign-in and sign-out
//!   routes, the bearer resolver, the grants routes, the approvals routes, the janitor and the revoke worker, with one
//!   revocation bus, so that every way a session or a grant ends closes the sockets it opened.
//! - [`Wired`]: what the host takes from it: [`Wired::authenticator`], [`Wired::routes`] and [`Wired::spawn`].
//!
//! The authenticator tells the credentials apart: a cookie is a person's session, a bearer token is judged as an agent's
//! access token and, in a development build that hands in its table of development tokens, looked up there first.

mod audit;
mod chain;
mod config;
mod proxies;
mod wire;

pub use config::{CLIENT_ID, CLIENT_SECRET, CLIENT_SECRET_FILE, Config, OPEN_SIGNUP_CAP, SIGNUP};
pub use proxies::{TRUSTED_PROXIES, trusted_proxies, trusted_proxies_from_env};
pub use wire::{Options, WireError, Wired, check, wire, wire_memory, wire_postgres};
