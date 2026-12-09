//! What the client is told: the issuer, who it is at the provider, where the browser comes back, and how long it waits.
//!
//! Everything is checked when the settings are made, so a client that exists has an issuer it can call, a client id the
//! provider's rules allow and a secret that is a secret. The client secret is an injected value (ADR-0022: from
//! `MELDFRAME_OIDC_CLIENT_SECRET` or a file, never argv, never logged, never in an error text): [`Secret`] writes
//! `<redacted>` for `Debug`, has no `Display`, and is read in one place only, where the `Authorization` header or the
//! form of the token request is made.

use crate::target::{Target, TargetError};
use meldframe_oidc::{plain_address, plain_client_id};
use std::fmt;
use std::time::Duration;

/// The longest the client waits for one exchange with the provider (ADR-0022, Bounds on every input: 5 seconds).
pub const MAX_TIMEOUT: Duration = Duration::from_secs(5);
/// The longest client secret, in bytes.
pub const MAX_SECRET: usize = 1024;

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
    /// The issuer is not a plain address (https, or http on loopback; no query, no fragment, no name and password).
    Issuer,
    /// The issuer is an `https` address and this build has no TLS stack.
    Https,
    /// The client id is empty, over 2,048 bytes or not visible ASCII.
    ClientId,
    /// The client secret is empty, over 1,024 bytes or holds a control character.
    Secret,
    /// The redirect address is not a plain address.
    RedirectUri,
    /// The time limit is zero or over 5 seconds.
    Timeout,
    /// The HTTP client could not be made.
    HttpClient,
}

impl fmt::Display for SettingsError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            SettingsError::Issuer => {
                "the issuer is not a plain address (http on loopback, no query, no fragment, no name and password)"
            }
            SettingsError::IdTokenLifetime => {
                "the ID token lifetime is 0 seconds: name what the provider issues, or leave it at the one hour the crate recommends"
            }
            SettingsError::Https => {
                "an https issuer is refused: this build has no TLS stack (ADR-0022 slice 10), so the issuer must be plain http on loopback"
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
        let issuer_target = Target::parse(issuer).map_err(|e| match e {
            TargetError::NoTls => SettingsError::Https,
            TargetError::Shape => SettingsError::Issuer,
        })?;
        if !plain_client_id(client_id) {
            return Err(SettingsError::ClientId);
        }
        // The browser is sent to this address and nothing is fetched from it, so it may be `https` although the issuer
        // cannot be (TLS ends at a reverse proxy in front of this server).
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
            .field("id_token_lifetime_secs", &self.id_token_lifetime_secs)
            .finish()
    }
}
