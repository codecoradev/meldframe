//! A thin axum adapter over the admission gate: REST (`POST /v1/files/{file}/tools/{tool}`) and WebSocket
//! (`GET /v1/ws`) both end in one handler, `Shared::submit`, which calls [`Submitter::submit`] and nothing
//! else. The adapter holds no policy: it authenticates, rate-limits, bounds size and time, parses, and maps
//! the answer to a stable code and an HTTP status.
//!
//! Order of work for every call: client rate limit, the token, the principal's rate limit, and only then the
//! body. The submitter blocks on its store, so each call runs on `spawn_blocking` under a timeout.

#[cfg(feature = "activity")]
pub mod activity;
#[cfg(feature = "mcp")]
mod adapter;
#[cfg(feature = "assets")]
pub mod assets;
mod auth;
mod bound;
#[cfg(feature = "capture")]
pub mod capture;
mod challenge;
pub mod changes;
#[cfg(feature = "mcp")]
mod check;
#[cfg(feature = "checkpoints")]
pub mod checkpoints;
mod config;
mod conn;
#[cfg(feature = "export")]
pub mod export;
#[cfg(feature = "files")]
pub mod files;
#[cfg(feature = "html-import")]
pub mod html_import;
pub mod live;
#[cfg(feature = "mcp")]
pub mod mcp;
mod names;
mod refuse;
mod reply;
mod rest;
#[cfg(feature = "review")]
pub mod review;
mod routing;
mod shared;
mod shutdown;
mod slots;
pub mod snapshot;
mod submit;
mod submitter;
#[cfg(feature = "variables-import")]
pub mod variables_import;
#[cfg(feature = "variant")]
pub mod variant;
mod wire;
mod ws;

pub use auth::{
    AuthError, AuthFuture, Authenticator, CLIENT_VERSION_HEADER, Credential, DEV_PERSONS_VAR,
    Denial, DevPersons, DevTokens, DevTokensRefused, Identity, LookupFuture, MAX_PERSONS,
    MIN_TOKEN_LEN, OriginError, PersonsError, PublicOrigin, RevocationBus, Revoked,
    SessionAuthenticator, SessionLimits, SessionLookup, SessionRecord, SessionRef, SpecError,
    WallClock, bearer, check_dev_listen, check_dev_tokens_allowed,
};
pub use challenge::{Challenger, Unauthenticated};
#[cfg(feature = "mcp")]
pub use check::{Check, check_of, standard};
pub use config::Config;
pub use conn::{CappedListener, real_client, serve, serve_with_shutdown};
pub use meldframe_host::batch::Guard;
pub use meldframe_ratelimit::{Clock, Rate, RateLimiter};
pub use names::{client_key, valid_file};
pub use reply::{Capacity, Failure, Reply};
pub use rest::peer;
#[cfg(feature = "mcp")]
pub use routing::router_with_mcp_config;
pub use routing::{router, routes};
pub use shared::{Shared, WriteHook, shared};
pub use shutdown::Shutdown;
pub use slots::{Slot, Slots};
pub use submitter::Submitter;
