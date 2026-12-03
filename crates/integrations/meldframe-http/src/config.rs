//! The limits of the adapter: [`Config`], the sizes, times, counts and budgets a call is held to.

use crate::Shutdown;
use crate::auth::{PublicOrigin, WallClock};
use meldframe_host::{AcceptedKinds, MinVersions};
use meldframe_ratelimit::{Clock, Rate};
use std::sync::Arc;
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

/// Limits of the adapter; a request over one is refused with its own code.
#[derive(Clone)]
pub struct Config {
    /// Most bytes of a request body or a WebSocket frame.
    pub max_body: usize,
    /// Longest the caller waits for a call (the server's lock included); then `timeout`, and the job may still write.
    pub timeout: Duration,
    /// Longest the body of a request may take to arrive.
    pub body_timeout: Duration,
    /// Blocking calls running or abandoned at once, in all; one more is `unavailable`. A timed out call keeps its slot.
    pub max_in_flight: usize,
    /// The same, per principal.
    pub max_per_principal: usize,
    /// A WebSocket with no frame for this long is closed.
    pub ws_idle: Duration,
    /// A WebSocket is closed when its count of limited frames (up one per limited, down one per allowed) reaches this.
    pub ws_max_limited: u32,
    /// Longest a reply or the closing frame may take to send; a client that does not read is dropped.
    pub ws_send_timeout: Duration,
    /// Budget per peer address, spent before the token is checked.
    pub per_client: Rate,
    /// Budget per principal (workspace and actor), spent before the body is read.
    pub per_principal: Rate,
    pub clock: Clock,
    /// Set at shutdown: every WebSocket is then closed with code 1001. Give the same handle to
    /// [`crate::serve_with_shutdown`]; the default is a flag nobody sets.
    pub shutdown: Shutdown,
    /// The client kinds served (U12); a call whose credential is of another kind is refused `client_kind_refused`.
    pub client_kinds: AcceptedKinds,
    /// The least version of each kind of client (E8.1.8); a kind with one must state its version in the
    /// [`crate::CLIENT_VERSION_HEADER`] header, and a call that states none, an unreadable one or an older one is refused
    /// `client_too_old`. The default sets none.
    pub min_client_versions: MinVersions,
    /// The origin the editor and the API are served from (ADR-0022), which names the session cookie and which a
    /// request that authenticates by cookie must come from. The default is none, and then no cookie is a credential
    /// on any route: nothing is accepted that cannot be checked.
    pub public_origin: Option<PublicOrigin>,
    /// The wall clock, in milliseconds since the Unix epoch (the rate limiter's `clock` is monotonic and is not this one):
    /// a socket opened with a bearer token ends when it says the token's expiry has come.
    pub wall_clock: WallClock,
    /// How often a socket of the submit transport looks at the credential it was opened with: its token's expiry, and
    /// whether its session was revoked (the live socket looks at its own poll). The look costs an atomic load.
    pub session_poll: Duration,
    /// How long a socket goes without asking whether its session is still current when nothing has said that it might
    /// not be (a revocation reaches it much sooner through the bus; this is what ends a socket whose session reached a
    /// limit, or whose message was lost, while it is silent).
    pub session_recheck: Duration,
}

impl std::fmt::Debug for Config {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Config")
            .field("max_body", &self.max_body)
            .finish_non_exhaustive()
    }
}

impl Default for Config {
    fn default() -> Self {
        Config {
            max_body: 1 << 20,
            timeout: Duration::from_secs(10),
            body_timeout: Duration::from_secs(10),
            max_in_flight: 32,
            max_per_principal: 4,
            ws_idle: Duration::from_secs(120),
            ws_max_limited: 5,
            ws_send_timeout: Duration::from_secs(10),
            per_client: Rate {
                burst: 60,
                per_second: 30,
            },
            per_principal: Rate {
                burst: 120,
                per_second: 60,
            },
            clock: {
                // Monotonic: a wall-clock step must not refill or freeze a bucket.
                let start = Instant::now();
                Arc::new(move || u64::try_from(start.elapsed().as_millis()).unwrap_or(u64::MAX))
            },
            shutdown: Shutdown::new(),
            client_kinds: AcceptedKinds::all(),
            min_client_versions: MinVersions::default(),
            public_origin: None,
            wall_clock: Arc::new(|| {
                let since = SystemTime::now().duration_since(UNIX_EPOCH);
                since.map_or(0, |d| u64::try_from(d.as_millis()).unwrap_or(u64::MAX))
            }),
            session_poll: Duration::from_millis(250),
            session_recheck: Duration::from_secs(60),
        }
    }
}
