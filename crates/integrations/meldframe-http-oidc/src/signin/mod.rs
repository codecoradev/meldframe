//! The sign-in routes (ADR-0022, slice 11b): begin a login, receive the provider's callback, start a session and set
//! its cookie.
//!
//! [`SignInRoutes`] is what a host builds from a [`SignInConfig`], the [`crate::OidcClient`], an identity store and an
//! [`AuthLog`], and mounts with [`SignInRoutes::router`]. It also hands out the cookie authenticator that judges the
//! cookies it sets. Nothing here is wired into the server binary: slice 13a does that.
//!
//! - `login`: `GET` and `POST /v1/auth/login` begin a login.
//! - `callback`: `GET /v1/auth/callback` finishes it.
//! - `session`: `GET /v1/session` says who the cookie is.
//! - `query`, `cookies`, `reply`: the strict reading of a query, the two cookies and the answers.
//! - `limits`, `entropy`, `log`: the rate windows, the injected randomness and the auth log seam.

mod callback;
mod config;
pub(crate) mod cookies;
mod entropy;
mod limits;
mod log;
mod login;
mod query;
pub(crate) mod reply;
mod routes;
mod service;
mod session;

pub use config::{CALLBACK_PATH, CALLBACK_TIMEOUT, ConfigError, SignInConfig};
pub use entropy::{Entropy, EntropyError, OsEntropy};
pub(crate) use limits::Window;
pub use log::{AuthLog, MEMORY_LOG_CAP, MemoryLog};
pub use reply::LoginError;
pub(crate) use routes::no_store;
pub use routes::{LOGIN_PATH, SESSION_PATH, SignInRoutes};
pub(crate) use service::{Service, declared_over, sign_out};
