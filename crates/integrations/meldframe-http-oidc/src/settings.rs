//! What the client is told: the issuer, who it is at the provider, where the browser comes back, and how long it waits.
//!
//! Everything is checked when the settings are made, so a client that exists has an issuer it can call, a client id the
//! provider's rules allow and a secret that is a secret. The client secret is an injected value (ADR-0022: from
//! `MELDFRAME_OIDC_CLIENT_SECRET` or a file, never argv, never logged, never in an error text): [`Secret`] writes
//! `<redacted>` for `Debug`, has no `Display`, and is read in one place only, where the `Authorization` header or the
//! form of the token request is made.

use crate::target::Target;
use meldframe_oidc::{plain_address, plain_client_id};
use std::fmt;
use std::net::IpAddr;
use std::time::Duration;

/// The longest the client waits for one exchange with the provider (ADR-0022, Bounds on every input: 5 seconds).
pub const MAX_TIMEOUT: Duration = Duration::from_secs(5);
/// The longest client secret, in bytes.
pub const MAX_SECRET: usize = 1024;
/// The most extra trust roots a client takes ([`Settings::trust_root_der`]), and the longest one, in bytes.
pub const MAX_ROOTS: usize = 4;
pub const MAX_ROOT_DER: usize = 16 * 1024;
/// The most names a client may be told to reach at an address of its own ([`Settings::pin_address`]).
pub const MAX_PINS: usize = 8;

/// A client secret. It cannot be printed, and it is compared with nothing.
#[derive(Clone)]
pub struct Secret(String);

impl Secret {
    /// A secret of 1 to 1,024 bytes with no control character. The text is not trimmed or changed.
    pub fn new(text: &str) -> Result<Secret, SettingsError> {
        if text.is_empty()
            || text.len() > MAX_SECRET
            || text.chars().any(meldframe_text::is_control_char)
        {
            return Err(SettingsError::Secret);
        }
        Ok(Secret(text.to_owned()))
    }

    /// The text, for the one place that sends it.
    pub(crate) fn expose(&self) -> &str {
        &self.0
    }
}

impl fmt::Debug for Secret {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("Secret(<redacted>)")
    }
}

/// Why the settings are refused. The words are for the operator at start-up, and repeat nothing that was given.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SettingsError {
    IdTokenLifetime,
    /// The issuer is not a plain address (https with a DNS name, or http on loopback; no query, no fragment, no name and
    /// password).
    Issuer,
    /// The client id is empty, over 2,048 bytes or not visible ASCII.
    ClientId,
    /// The client secret is empty, over 1,024 bytes or holds a control character.
    Secret,
    /// The redirect address is not a plain address.
    RedirectUri,
    /// The time limit is zero or over 5 seconds.
    Timeout,
    /// The HTTP client could not be made (a trust root that is no certificate, among other things).
    HttpClient,
    /// The HTTP client could not be made because the host has no CA certificates to check an `https` provider with.
    NoCaCertificates,
    /// An extra trust root is empty or over 16 KiB, or there are more than four.
    TrustRoot,
    /// A pinned name is not a DNS name of two labels or more, or more than eight were pinned.
    PinnedHost,
}

impl fmt::Display for SettingsError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            SettingsError::Issuer => {
                "the issuer is not a plain address (https with a lower-case DNS name, or http on loopback; no query, no fragment, no name and password)"
            }
            SettingsError::IdTokenLifetime => {
                "the ID token lifetime is 0 seconds: name what the provider issues, or leave it at the one hour the crate recommends"
            }
            SettingsError::ClientId => {
                "the client id is empty, over 2,048 bytes or has a character that is not visible ASCII"
            }
            SettingsError::Secret => {
                "the client secret is empty, over 1,024 bytes or holds a control character"
            }
            SettingsError::RedirectUri => "the redirect address is not a plain address",
            SettingsError::Timeout => "the time limit is zero or over 5 seconds",
            SettingsError::HttpClient => "the HTTP client could not be made",
            SettingsError::NoCaCertificates => {
                "the HTTP client could not be made: no CA certificates were found on this host to check the identity provider with; install the ca-certificates package (a container image needs it) or point SSL_CERT_FILE or SSL_CERT_DIR at your certificate authorities"
            }
            SettingsError::TrustRoot => {
                "an extra trust root is empty or over 16 KiB, or more than four were given"
            }
            SettingsError::PinnedHost => {
                "a pinned name is not a lower-case DNS name of two labels or more, or more than eight were pinned"
            }
        })
    }
}

impl std::error::Error for SettingsError {}

/// The settings of a client.
#[derive(Clone)]
pub struct Settings {
    pub(crate) issuer: String,
    pub(crate) issuer_target: Target,
    pub(crate) client_id: String,
    pub(crate) secret: Secret,
    pub(crate) redirect_uri: String,
    pub(crate) timeout: Duration,
    pub(crate) other_origins: bool,
    /// Certificates (DER) trusted in addition to the system's: see [`Settings::trust_root_der`].
    pub(crate) extra_roots: Vec<Vec<u8>>,
    /// Names reached at an address of the settings' choosing instead of asking DNS: see [`Settings::pin_address`].
    pub(crate) pins: Vec<(String, IpAddr)>,
    /// The most `exp - iat` an ID token may carry, in seconds. The provider's
    /// default for this deployment (better-auth issues 10-hour ID tokens, and
    /// the crate's recommended cap is one hour) — the operator names what their
    /// provider does. Read from `MELDFRAME_OIDC_ID_TOKEN_TTL_S` by the assembly.
    pub(crate) id_token_lifetime_secs: u64,
}

impl Settings {
    /// Settings for `issuer` (the one the provider's discovery document must name, to the byte), `client_id` and
    /// `client_secret` (the confidential client of the web sign-in) and `redirect_uri` (the exact address registered at
    /// the provider, `<public>/v1/auth/callback`). The time limit is the 5 seconds of the ADR.
    pub fn new(
        issuer: &str,
        client_id: &str,
        client_secret: &str,
        redirect_uri: &str,
    ) -> Result<Settings, SettingsError> {
        let issuer_target = Target::parse(issuer).map_err(|_| SettingsError::Issuer)?;
        if !plain_client_id(client_id) {
            return Err(SettingsError::ClientId);
        }
        // The browser is sent to this address and nothing is fetched from it: it is the public address of this server,
        // `https` when TLS ends at a reverse proxy in front of it.
        if !plain_address(redirect_uri) {
            return Err(SettingsError::RedirectUri);
        }
        Ok(Settings {
            issuer: issuer.to_owned(),
            issuer_target,
            client_id: client_id.to_owned(),
            secret: Secret::new(client_secret)?,
            redirect_uri: redirect_uri.to_owned(),
            timeout: MAX_TIMEOUT,
            other_origins: false,
            extra_roots: Vec::new(),
            pins: Vec::new(),
            id_token_lifetime_secs: meldframe_oidc::MAX_ID_TOKEN_LIFETIME_SECS,
        })
    }

    /// A shorter time limit for one exchange (at least 1 ms, at most [`MAX_TIMEOUT`]). A longer one is refused: the
    /// ADR's 5 seconds is a bound, not a default.
    pub fn timeout(mut self, limit: Duration) -> Result<Settings, SettingsError> {
        if limit.is_zero() || limit > MAX_TIMEOUT {
            return Err(SettingsError::Timeout);
        }
        self.timeout = limit;
        Ok(self)
    }

    /// Lets the endpoints of the discovery document be on another origin than the issuer. Off by default: the token
    /// endpoint gets the client secret, so it is held to the origin that was configured. M2 S0 shows whether Gatehouse
    /// needs this.
    pub fn allow_other_origins(mut self) -> Settings {
        self.other_origins = true;
        self
    }

    /// Trusts one more certificate authority (its certificate, DER), in addition to the system's. For a provider behind
    /// a private authority, and for the tests, which sign a stub provider with a throwaway one. It adds a root and
    /// never takes one away or turns a check off: the chain, the name and the dates of every connection are still
    /// checked. At most four roots of 16 KiB.
    pub fn trust_root_der(mut self, der: &[u8]) -> Result<Settings, SettingsError> {
        if der.is_empty() || der.len() > MAX_ROOT_DER || self.extra_roots.len() >= MAX_ROOTS {
            return Err(SettingsError::TrustRoot);
        }
        self.extra_roots.push(der.to_vec());
        Ok(self)
    }

    /// Reaches `host` (a lower-case DNS name of two labels or more) at `address` and does not ask DNS for it. The
    /// certificate is still checked for `host`, so this moves the connection and not the trust: for a deployment that
    /// reaches the provider by a private address, and for the tests. The port is the one of the URL. At most eight.
    pub fn pin_address(mut self, host: &str, address: IpAddr) -> Result<Settings, SettingsError> {
        if !meldframe_text::dns_name(host, 2) || self.pins.len() >= MAX_PINS {
            return Err(SettingsError::PinnedHost);
        }
        self.pins.push((host.to_owned(), address));
        Ok(self)
    }

    /// The most `exp - iat` an ID token from the provider may carry, in seconds. The crate recommends one hour
    /// ([`meldframe_oidc::MAX_ID_TOKEN_LIFETIME_SECS`]); a provider that issues longer-lived ID tokens (better-auth's
    /// default is 10 hours) names what it does here, and a value below one is refused: a token that cannot outlive
    /// the exchange is not a setting that was meant.
    pub fn id_token_lifetime_secs(mut self, secs: u64) -> Result<Settings, SettingsError> {
        if secs == 0 {
            return Err(SettingsError::IdTokenLifetime);
        }
        self.id_token_lifetime_secs = secs;
        Ok(self)
    }

    pub fn id_token_lifetime(&self) -> u64 {
        self.id_token_lifetime_secs
    }

    pub fn issuer(&self) -> &str {
        &self.issuer
    }

    pub fn client_id(&self) -> &str {
        &self.client_id
    }

    pub fn redirect_uri(&self) -> &str {
        &self.redirect_uri
    }
}

impl fmt::Debug for Settings {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Settings")
            .field("issuer", &self.issuer)
            .field("client_id", &self.client_id)
            .field("secret", &self.secret)
            .field("redirect_uri", &self.redirect_uri)
            .field("timeout", &self.timeout)
            .field("other_origins", &self.other_origins)
            .field("extra_roots", &self.extra_roots.len())
            .field("pins", &self.pins)
            .field("id_token_lifetime_secs", &self.id_token_lifetime_secs)
            .finish()
    }
}
