//! What the sign-in routes are told: the public origin, the clock, the limits of a session, who may sign up, the
//! randomness and the rate limits. Checked together with the OIDC client when the routes are made.

use super::entropy::{Entropy, OsEntropy};
use meldframe_auth::{PublicOrigin, RevocationBus, SessionLimits, WallClock};
use meldframe_identity::SignupPolicy;
use std::fmt;
use std::sync::Arc;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

/// The path of the callback, which the provider has registered with the origin in front of it.
pub const CALLBACK_PATH: &str = "/v1/auth/callback";

/// The most a whole callback may take (ADR-0022, "Bounds on every input": 10 seconds).
pub const CALLBACK_TIMEOUT: Duration = Duration::from_secs(10);

/// See the module documentation. The fields are public to be changed after [`SignInConfig::new`]; the defaults are the
/// working defaults of ADR-0022.
#[derive(Clone)]
pub struct SignInConfig {
    /// The origin the editor and the API are served from: it names the cookies, and a `POST` must come from it.
    pub public_origin: PublicOrigin,
    /// The wall clock in milliseconds since the Unix epoch, the same one the cookie authenticator judges by.
    pub wall_clock: WallClock,
    /// The idle and absolute limits of a session (8 and 24 hours): the authenticator that these routes build and the
    /// store judge by them, and the session cookie lives as long as the absolute one.
    pub limits: SessionLimits,
    /// Who may sign up: an allow-list by default.
    pub signup: SignupPolicy,
    /// Whether a callback with no `iss` is refused whatever the provider says. A provider that says in its discovery
    /// document that it sends one (RFC 9207) is held to it in any case.
    pub require_iss: bool,
    /// The random bytes of a login, a cookie and an id.
    pub entropy: Arc<dyn Entropy>,
    /// Calls of the login route for one client address in a minute (10).
    pub login_per_minute: u32,
    /// Calls of the callback route for one client address in a minute (20).
    pub callback_per_minute: u32,
    /// Logins one client address may begin in the life of an attempt, 10 minutes (10): the cap on live attempts for
    /// an address, kept in memory so that no address is stored.
    pub attempts_per_address: u32,
    /// Calls of `GET /v1/session` for one client address in a minute (120): a page asks once when it opens and again
    /// when a socket closes, so the limit is for a loop and not for a person.
    pub session_per_minute: u32,
    /// The time a whole callback may take (10 seconds).
    pub callback_timeout: Duration,
    /// The revocation bus the cookie authenticator of these routes announces ended sessions on (slice 13a). `None`, the
    /// default, gives it a bus of its own, which is right for routes that serve their own sockets; a server whose sockets
    /// also carry an agent's grant (`meldframe_auth::LiveGrants`) hands both the one bus its sockets read.
    pub bus: Option<Arc<RevocationBus>>,
}

impl SignInConfig {
    /// The defaults, for a server that serves its pages at `public_origin`, with the system clock and the operating
    /// system's randomness.
    pub fn new(public_origin: PublicOrigin, signup: SignupPolicy) -> Self {
        SignInConfig {
            public_origin,
            wall_clock: Arc::new(|| {
                let since = SystemTime::now().duration_since(UNIX_EPOCH);
                since.map_or(0, |d| u64::try_from(d.as_millis()).unwrap_or(u64::MAX))
            }),
            limits: SessionLimits::default(),
            signup,
            require_iss: false,
            entropy: Arc::new(OsEntropy),
            login_per_minute: 10,
            callback_per_minute: 20,
            attempts_per_address: 10,
            session_per_minute: 120,
            callback_timeout: CALLBACK_TIMEOUT,
            bus: None,
        }
    }

    /// The address the provider must have registered for the callback: the public origin and [`CALLBACK_PATH`].
    pub fn callback_url(&self) -> String {
        format!("{}{CALLBACK_PATH}", self.public_origin.as_str())
    }

    /// How long a login attempt lives, in milliseconds. It is the life the store gives an attempt, and what the
    /// per-address cap counts over.
    pub(crate) fn attempt_life_ms(&self) -> u64 {
        meldframe_identity::ATTEMPT_LIFE_MS
    }

    pub(crate) fn check(&self) -> Result<(), ConfigError> {
        let rates = [
            self.login_per_minute,
            self.callback_per_minute,
            self.attempts_per_address,
            self.session_per_minute,
        ];
        if rates.contains(&0) || self.callback_timeout.is_zero() {
            return Err(ConfigError::Limit);
        }
        Ok(())
    }
}

impl fmt::Debug for SignInConfig {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("SignInConfig")
            .field("public_origin", &self.public_origin)
            .field("limits", &self.limits)
            .field("signup", &self.signup)
            .field("require_iss", &self.require_iss)
            .finish_non_exhaustive()
    }
}

/// Why the routes cannot be made. The words are for the operator at start-up and repeat nothing that was given.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ConfigError {
    /// The redirect address of the OIDC client is not `<public origin>/v1/auth/callback`: the provider would send the
    /// person to an address these routes do not serve, or to another site.
    RedirectMismatch,
    /// A rate or the time of a callback is zero.
    Limit,
}

impl fmt::Display for ConfigError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            ConfigError::RedirectMismatch => {
                "the redirect address of the OIDC client is not the public origin and /v1/auth/callback"
            }
            ConfigError::Limit => "a rate limit or the time of a callback is zero",
        })
    }
}

impl std::error::Error for ConfigError {}
