//! The limits an operator may set at deploy time through `MELDFRAME_*` variables, parsed once at start.
//!
//! Each variable has one pure parser with bounds. An unset variable keeps the default this server always had, and a bad
//! value is an error that names the variable, never a silent default. `docs/operations.md` explains each one.

use crate::{LIVE_CONFIG, MAX_LIVE_STREAMS};
use meldframe_host::{AcceptedKinds, MinVersions};
use meldframe_http_observe::settings::{LOG, LOG_FORMAT, METRICS_LISTEN};
use meldframe_http_observe::{Format, Level, parse_format, parse_level, parse_listen};
use meldframe_stream::Config;
use std::net::SocketAddr;

/// One variable: its name, the value used when it is unset, and the inclusive bounds a set value must be inside.
/// The floor is never below 1 and the ceiling is a guard rail against a typo, not a claim of capacity: none of the
/// ceilings was load tested.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Limit {
    pub name: &'static str,
    pub default: u64,
    pub min: u64,
    pub max: u64,
}

/// Open TCP connections served at once, the REST, MCP and WebSocket ones together; more wait in the OS backlog. Each
/// one is a file descriptor, so the ceiling is the order of a raised `ulimit -n`.
pub const MAX_CONNECTIONS: Limit = Limit {
    name: "MELDFRAME_MAX_CONNECTIONS",
    default: 512,
    min: 1,
    max: 65_536,
};
/// Open connections one client (an IPv4 address or an IPv6 /64) may hold. Behind a reverse proxy the proxy is the
/// client, so a deployment there sets it equal to [`MAX_CONNECTIONS`].
pub const MAX_CONNECTIONS_PER_CLIENT: Limit = Limit {
    name: "MELDFRAME_MAX_CONNECTIONS_PER_CLIENT",
    default: 32,
    min: 1,
    max: 65_536,
};
/// Live streams (one WebSocket on `/v1/live/{file}` is one stream) across all files.
pub const LIVE_MAX_STREAMS: Limit = Limit {
    name: "MELDFRAME_LIVE_MAX_STREAMS",
    default: MAX_LIVE_STREAMS as u64,
    min: 1,
    max: 65_536,
};
/// Live streams on one file.
pub const LIVE_STREAMS_PER_FILE: Limit = Limit {
    name: "MELDFRAME_LIVE_STREAMS_PER_FILE",
    default: LIVE_CONFIG.max_streams as u64,
    min: 1,
    max: 65_536,
};
/// Connections of the Postgres pool. 100 is the `max_connections` a stock Postgres starts with, so a larger pool
/// could not be served by a default database anyway.
pub const DB_POOL: Limit = Limit {
    name: "MELDFRAME_DB_POOL",
    default: 8,
    min: 1,
    max: 100,
};
/// Seconds of silence after which a submit socket (`/v1/ws`) is closed. The live socket does not use it.
pub const WS_IDLE_SECS: Limit = Limit {
    name: "MELDFRAME_WS_IDLE_SECS",
    default: 120,
    min: 1,
    max: 3_600,
};
/// Seconds the server waits at shutdown (SIGTERM or SIGINT) for open connections to end before it exits. An orchestrator's
/// stop timeout should be longer than this.
pub const SHUTDOWN_SECS: Limit = Limit {
    name: "MELDFRAME_SHUTDOWN_SECS",
    default: 10,
    min: 1,
    max: 120,
};

/// The client kinds the server accepts (`web`, `desktop`, `agent`, comma separated). Unset accepts all of them.
pub const CLIENT_KINDS: &str = "MELDFRAME_CLIENT_KINDS";

/// The least version of a kind of client, as `kind=major.minor.patch` entries, comma separated
/// (`desktop=0.3.0`). A kind with an entry must state its version in the `X-Meldframe-Client-Version` header. Unset
/// sets no minimum for any kind.
pub const MIN_CLIENT_VERSION: &str = "MELDFRAME_MIN_CLIENT_VERSION";

/// The value of `limit` in `raw` (the variable's text, `None` when it is unset). Surrounding whitespace is trimmed;
/// what is left must be a whole number made of digits inside the bounds. An empty value is an error: a template that
/// leaves the variable empty is a mistake to show, and a default taken in silence would hide it.
pub fn parse_limit(limit: &Limit, raw: Option<&str>) -> Result<u64, String> {
    let name = limit.name;
    let Some(raw) = raw else {
        return Ok(limit.default);
    };
    let text = raw.trim();
    if text.is_empty() {
        return Err(format!(
            "{name} is set but empty; unset it to use the default {}",
            limit.default
        ));
    }
    if !text.bytes().all(|b| b.is_ascii_digit()) {
        return Err(format!("{name}: {text:?} is not a whole number of digits"));
    }
    let value: u64 = text
        .parse()
        .map_err(|_| format!("{name}: {text} is too large (the most is {})", limit.max))?;
    if value < limit.min || value > limit.max {
        return Err(format!(
            "{name} must be between {} and {}, got {value}",
            limit.min, limit.max
        ));
    }
    Ok(value)
}

/// The effective limits of one server process.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Settings {
    pub max_connections: usize,
    pub max_connections_per_client: usize,
    pub live_max_streams: usize,
    pub live_streams_per_file: usize,
    pub db_pool: u32,
    pub ws_idle_secs: u64,
    pub shutdown_secs: u64,
    pub client_kinds: AcceptedKinds,
    pub min_client_versions: MinVersions,
    /// The least important event written to the log (`MELDFRAME_LOG`).
    pub log: Level,
    /// The shape of a log line (`MELDFRAME_LOG_FORMAT`).
    pub log_format: Format,
    /// Where the counters are served, on a loopback address; `None` serves none (`MELDFRAME_METRICS_LISTEN`).
    pub metrics_listen: Option<SocketAddr>,
}

impl Default for Settings {
    fn default() -> Self {
        Settings {
            max_connections: MAX_CONNECTIONS.default as usize,
            max_connections_per_client: MAX_CONNECTIONS_PER_CLIENT.default as usize,
            live_max_streams: LIVE_MAX_STREAMS.default as usize,
            live_streams_per_file: LIVE_STREAMS_PER_FILE.default as usize,
            db_pool: DB_POOL.default as u32,
            ws_idle_secs: WS_IDLE_SECS.default,
            shutdown_secs: SHUTDOWN_SECS.default,
            client_kinds: AcceptedKinds::all(),
            min_client_versions: MinVersions::default(),
            log: Level::INFO,
            log_format: Format::Text,
            metrics_listen: None,
        }
    }
}

impl Settings {
    /// The settings of the process environment; an error names the variable that is wrong.
    pub fn from_env() -> Result<Self, String> {
        // A value that is not text becomes replacement characters, which no limit accepts.
        Self::from_lookup(|name| std::env::var_os(name).map(|v| v.to_string_lossy().into_owned()))
    }

    /// The settings `get` gives (the variable's text by name), checked against each other. Tests pass a map here and
    /// leave the process environment alone.
    ///
    /// One relationship is refused: a per-client cap above the connection cap, which could never bind and is most
    /// likely two values swapped (set it equal to turn the per-client cap off). When only the connection cap is set,
    /// below the default per-client cap, the per-client cap follows it down. A per-file stream cap above the
    /// server-wide one, or a server-wide stream cap above the connection cap (the default is above it), is harmless:
    /// the lower of the two binds, so both are accepted.
    pub fn from_lookup(get: impl Fn(&str) -> Option<String>) -> Result<Self, String> {
        let read = |l: &Limit| parse_limit(l, get(l.name).as_deref());
        let max_connections = read(&MAX_CONNECTIONS)?;
        let per_client = match get(MAX_CONNECTIONS_PER_CLIENT.name) {
            None => MAX_CONNECTIONS_PER_CLIENT.default.min(max_connections),
            Some(raw) => parse_limit(&MAX_CONNECTIONS_PER_CLIENT, Some(&raw))?,
        };
        if per_client > max_connections {
            return Err(format!(
                "{} ({per_client}) is above {} ({max_connections}); the per-client cap could never bind, \
                 so one of the two is a mistake (set them equal to turn the per-client cap off)",
                MAX_CONNECTIONS_PER_CLIENT.name, MAX_CONNECTIONS.name
            ));
        }
        Ok(Settings {
            max_connections: max_connections as usize,
            max_connections_per_client: per_client as usize,
            live_max_streams: read(&LIVE_MAX_STREAMS)? as usize,
            live_streams_per_file: read(&LIVE_STREAMS_PER_FILE)? as usize,
            db_pool: read(&DB_POOL)? as u32,
            ws_idle_secs: read(&WS_IDLE_SECS)?,
            shutdown_secs: read(&SHUTDOWN_SECS)?,
            client_kinds: match get(CLIENT_KINDS) {
                None => AcceptedKinds::all(),
                Some(raw) => {
                    AcceptedKinds::parse(&raw).map_err(|e| format!("{CLIENT_KINDS}: {e}"))?
                }
            },
            min_client_versions: match get(MIN_CLIENT_VERSION) {
                None => MinVersions::default(),
                Some(raw) => {
                    MinVersions::parse(&raw).map_err(|e| format!("{MIN_CLIENT_VERSION}: {e}"))?
                }
            },
            log: parse_level(get(LOG).as_deref())?,
            log_format: parse_format(get(LOG_FORMAT).as_deref())?,
            metrics_listen: parse_listen(get(METRICS_LISTEN).as_deref())?,
        })
    }

    /// The per-file stream limits: [`LIVE_CONFIG`] with the cap of streams on one file replaced.
    pub fn live_config(&self) -> Config {
        Config {
            max_streams: self.live_streams_per_file,
            ..LIVE_CONFIG
        }
    }

    /// One line with every effective value, for the log at start. It holds numbers and kind names only.
    pub fn summary(&self) -> String {
        format!(
            "limits max_connections={} max_connections_per_client={} live_max_streams={} \
             live_streams_per_file={} db_pool={} ws_idle_secs={} shutdown_secs={} client_kinds={} min_client_version={} \
             log={} log_format={} metrics={}",
            self.max_connections,
            self.max_connections_per_client,
            self.live_max_streams,
            self.live_streams_per_file,
            self.db_pool,
            self.ws_idle_secs,
            self.shutdown_secs,
            self.client_kinds.names().replace(", ", ","),
            match self.min_client_versions.names() {
                n if n.is_empty() => "none".to_owned(),
                n => n.replace(", ", ","),
            },
            self.log.to_string().to_ascii_lowercase(),
            self.log_format.as_str(),
            self.metrics_listen
                .map_or_else(|| "off".to_owned(), |a| a.to_string())
        )
    }
}
