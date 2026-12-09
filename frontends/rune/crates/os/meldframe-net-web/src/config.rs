//! What the browser half needs to reach a server: which file to open and who the edits are made as.
//! The address is the page's own origin, so there is none to configure: the same-origin rule keeps
//! the token away from this crate (a same-origin request carries the browser's credential, never a
//! token in code), and a page served from another origin cannot reach the server at all (the server
//! answers no CORS preflight).
//!
//! The origin is read from `window.location`, which a test harness cannot call: `WebConfig::of`
//! takes the origin text, and `from_window` is the one line that reads the page. A dev proxy (`just
//! web-rune-live`) maps `/v1` on the page's origin to the development server and adds the token;
//! a same-origin server needs no proxy.

use meldframe_net_core::link::Fallback;
use meldframe_net_core::segment;
#[cfg(target_arch = "wasm32")]
use web_sys::Location;

/// The file a development server is seeded with (`just dev`), for the proxy recipe's default.
pub const DEFAULT_FILE: &str = "file_dev";
/// The actor of the development token (`MELDFRAME_DEV_TOKENS` of `just dev`): the app must know it
/// to tell its own events.
pub const DEFAULT_ACTOR: &str = "agent:dev";

/// Why a configuration could not be made. No variant holds a secret (there is none here).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ConfigError {
    /// An origin that is not `http://host[:port]` (the page was served from a URL this crate
    /// cannot turn into a server root).
    BadOrigin(String),
}

impl std::fmt::Display for ConfigError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            ConfigError::BadOrigin(s) => {
                write!(f, "{s:?} is not an origin like http://127.0.0.1:8090")
            }
        }
    }
}

impl std::error::Error for ConfigError {}

/// Where the server is and which file of it the shell opens.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct WebConfig {
    /// The server root as the page sees it, without a trailing slash (`http://127.0.0.1:8090`):
    /// every request path is appended to it.
    pub server: String,
    /// The file to open and keep live.
    pub file: String,
    /// Who the edits are made as. The app layer needs it to tell its own events; it is not sent
    /// anywhere (the server knows the actor from the credential, not from the client).
    pub actor: String,
    /// When the half may ask for the changes of the file instead of keeping a socket
    /// (`meldframe_net_core::link::poll`): after three attempts at the socket in a row failed, unless this says otherwise.
    pub fallback: Fallback,
}

impl WebConfig {
    /// A configuration over `origin` (the scheme and authority of the page, no trailing slash).
    pub fn of(
        origin: &str,
        file: impl Into<String>,
        actor: impl Into<String>,
    ) -> Result<WebConfig, ConfigError> {
        let ok = |s: &str| {
            s.starts_with("http://") && !s["http://".len()..].is_empty() && !s.ends_with('/')
        };
        if !ok(origin) {
            return Err(ConfigError::BadOrigin(origin.to_string()));
        }
        Ok(WebConfig {
            server: origin.to_string(),
            file: file.into(),
            actor: actor.into(),
            fallback: Fallback::AFTER_THREE,
        })
    }

    /// The same configuration with another rule for the polling fallback.
    #[must_use]
    pub fn with_fallback(mut self, fallback: Fallback) -> WebConfig {
        self.fallback = fallback;
        self
    }

    /// The origin of the page. `Err` when the page has no window or its origin is not an `http://`
    /// one (a `file://` page has no server to reach).
    #[cfg(target_arch = "wasm32")]
    pub fn from_window(
        file: impl Into<String>,
        actor: impl Into<String>,
    ) -> Result<WebConfig, ConfigError> {
        let Some(location) = web_sys::window().map(|w| w.location()) else {
            return Err(ConfigError::BadOrigin("no window".into()));
        };
        read_origin(&location).and_then(|o| WebConfig::of(&o, file, actor))
    }

    /// The absolute URL of the snapshot route (`GET`).
    pub fn snapshot_url(&self) -> String {
        format!("{}/v1/files/{}", self.server, segment(&self.file))
    }

    /// The absolute URL of the live route (`GET`, upgraded to a WebSocket). Same origin, so the
    /// browser sends the credential it has for the page and no URL token is needed.
    pub fn live_url(&self, after: u64) -> String {
        format!(
            "{}/v1/live/{}?after={after}",
            self.server,
            segment(&self.file)
        )
    }

    /// The absolute URL of the route that applies one op (`POST`).
    pub fn ops_url(&self) -> String {
        format!(
            "{}/v1/files/{}/tools/{}",
            self.server,
            segment(&self.file),
            meldframe_net_core::TOOL
        )
    }
}

/// The origin parts of the page's address (`Location::origin`).
#[cfg(target_arch = "wasm32")]
fn read_origin(location: &Location) -> Result<String, ConfigError> {
    location
        .origin()
        .map_err(|_| ConfigError::BadOrigin("the page has no origin".into()))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_origin_is_http_and_without_a_trailing_slash() {
        let c = WebConfig::of("http://127.0.0.1:8090", "file_dev", "agent:dev").expect("a config");
        assert_eq!(c.snapshot_url(), "http://127.0.0.1:8090/v1/files/file_dev");
        assert_eq!(
            c.live_url(7),
            "http://127.0.0.1:8090/v1/live/file_dev?after=7"
        );
        assert_eq!(
            c.ops_url(),
            "http://127.0.0.1:8090/v1/files/file_dev/tools/apply_commands"
        );
    }

    #[test]
    fn the_fallback_is_on_after_three_failures_unless_told_otherwise() {
        let c = WebConfig::of("http://127.0.0.1:8090", "f", "a").expect("a config");
        assert_eq!(c.fallback, Fallback::AFTER_THREE);
        assert_eq!(c.with_fallback(Fallback::OFF).fallback, Fallback::OFF);
    }

    #[test]
    fn an_origin_that_is_not_http_is_refused() {
        assert!(WebConfig::of("https://example.com", "f", "a").is_err());
        assert!(WebConfig::of("http://", "f", "a").is_err());
        assert!(WebConfig::of("http://127.0.0.1:8090/", "f", "a").is_err());
    }

    #[test]
    fn a_file_name_is_one_encoded_segment() {
        let c = WebConfig::of("http://127.0.0.1:8090", "my file/é", "a").expect("a config");
        assert_eq!(
            c.snapshot_url(),
            "http://127.0.0.1:8090/v1/files/my%20file%2F%C3%A9"
        );
    }
}
