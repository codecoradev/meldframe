//! The OIDC client of the server (ADR-0022, slice 11a): what the sign-in routes (slice 11b) and the agent resolver (slice
//! 15b) call to reach the identity provider. It makes no route, sets no cookie and keeps no session.
//!
//! - [`Settings`]: the issuer, the client id, the client secret (a [`Secret`] that cannot be printed) and the redirect
//!   address, checked when they are made. The issuer is `https` with a DNS name (never an IP address) or plain `http`
//!   on loopback, and nothing else: no setting and no discovery document can make the client call another host in the
//!   clear. An `https` connection is checked every time (chain, name, dates, TLS 1.2 or later) with no way to turn the
//!   check off.
//! - [`OidcClient::discovery`]: the discovery document, checked ([`Discovery`]: the issuer equal to the configured one,
//!   each endpoint a plain address on the issuer's origin, PKCE S256, RS256 and a client authentication method that the
//!   client has), cached.
//! - [`OidcClient::keys_for_token`]: the key set to judge a token with, cached by the rules of ADR-0022 (fresh for an
//!   hour, served stale for up to 24 hours when the provider cannot be reached, fetched again at most once a minute for a
//!   `kid` it does not have, and single flight).
//! - [`OidcClient::authorization_url`] and [`OidcClient::sign_in`]: the URL the browser is sent to, and the exchange of
//!   the code (with the PKCE verifier and the client secret) and the verification of the ID token that comes back.
//!
//! Every call to the provider has the limits of the ADR (`fetch.rs`): a time limit on the whole exchange (5 seconds at
//! most), no redirect, 64 KiB, JSON only. Every failure is an [`OidcError`] with a stable code and a mapping to the
//! app: the `login_error` of the sign-in page and the refusal `unavailable` (HTTP 503, retryable) for an outage, never
//! a `401`. The code of an error and the `Debug` of every type here repeat nothing the provider said, no token, no
//! subject and no secret.

pub mod admin;
mod build_failure;
mod cache;
mod client;
mod clock;
mod discovery;
mod error;
mod exchange;
mod fetch;
mod janitor;
mod keys;
mod revoke;
mod settings;
mod signin;
mod signout;
mod target;
mod worker;

pub use cache::{FIRST_RETRY_SECS, FRESH_SECS, REFETCH_SECS, STALE_SECS};
pub use client::{OidcClient, SignedIn};
pub use clock::{Clock, SystemClock};
pub use discovery::{ClientAuth, Discovery};
pub use error::{
    Cause, DocumentProblem, Endpoint, ExchangeProblem, OidcError, Refusal, RevokeProblem,
    UNAVAILABLE,
};
pub use exchange::MAX_CODE;
pub use fetch::MAX_REPLY;
pub use janitor::{JANITOR_EVERY, Janitor, Swept};
pub use keys::kid_hint;
pub use settings::{
    MAX_PINS, MAX_ROOT_DER, MAX_ROOTS, MAX_SECRET, MAX_TIMEOUT, Secret, Settings, SettingsError,
};
pub use signin::{
    AuthLog, CALLBACK_PATH, CALLBACK_TIMEOUT, ConfigError, Entropy, EntropyError, LOGIN_PATH,
    LoginError, MEMORY_LOG_CAP, MemoryLog, OsEntropy, SESSION_PATH, SignInConfig, SignInRoutes,
};
pub use signout::{BACKCHANNEL_PATH, LOGOUT_PATH, SignOutConfig, SignOutRoutes};
pub use worker::{DEFAULT_POLL, PASS_LIMIT, Pass, RevokeWorker};
