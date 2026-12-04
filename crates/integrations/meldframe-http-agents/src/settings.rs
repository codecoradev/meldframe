//! The configuration of the protected resource (ADR-0022, slice 15b): three variables, read once at start.
//!
//! - `MELDFRAME_PUBLIC_ORIGIN`: the origin the server is reached at, in its canonical spelling (`https://meldframe.example`,
//!   or `http://127.0.0.1:8080` for a development server). The resource is this and `/mcp`.
//! - `MELDFRAME_OIDC_ISSUER`: the issuer of the authorization server that issues the tokens of agents (Gatehouse).
//! - `MELDFRAME_TIER_SCOPES`: `off` (the default) or `required`: whether the three risk tiers travel as scopes.
//!
//! With neither of the first two set there is no protected resource: no metadata route, and a 401 of `/mcp` keeps the
//! bare `Bearer` it always had. With one of them set and not the other, or an empty value, or a value that is not
//! valid, the server does not start, and the message names the variable: a half configuration that served nothing,
//! or a wrong address in a document a client trusts, is worse than a start that stops. Nothing is read from a
//! request, and no value is repeated in an error.

use crate::{Protected, ProtectedError};
use meldframe_auth::PublicOrigin;
use meldframe_oidc::TierMode;

/// The variable that names the origin of the server.
pub const PUBLIC_ORIGIN: &str = "MELDFRAME_PUBLIC_ORIGIN";
/// The variable that names the issuer of the authorization server.
pub const OIDC_ISSUER: &str = "MELDFRAME_OIDC_ISSUER";
/// The variable that says whether the tiers travel as scopes.
pub const TIER_SCOPES: &str = "MELDFRAME_TIER_SCOPES";

impl Protected {
    /// The protected resource of the process environment, or `None` when neither the origin nor the issuer is set.
    /// A value that is not text becomes replacement characters, which none of the three accepts.
    pub fn from_env() -> Result<Option<Protected>, String> {
        Self::from_lookup(|name| std::env::var_os(name).map(|v| v.to_string_lossy().into_owned()))
    }

    /// The protected resource that `get` (the variable's text by name) describes. Tests pass a map here and leave the
    /// process environment alone.
    pub fn from_lookup(get: impl Fn(&str) -> Option<String>) -> Result<Option<Protected>, String> {
        let (origin, issuer, tiers) = (get(PUBLIC_ORIGIN), get(OIDC_ISSUER), get(TIER_SCOPES));
        let (origin, issuer) = match (origin, issuer) {
            (None, None) => {
                return match tiers {
                    None => Ok(None),
                    Some(_) => Err(format!(
                        "{TIER_SCOPES} is set but {PUBLIC_ORIGIN} and {OIDC_ISSUER} are not; set both, or unset it"
                    )),
                };
            }
            (Some(origin), Some(issuer)) => (origin, issuer),
            (Some(_), None) => {
                return Err(format!("{PUBLIC_ORIGIN} is set but {OIDC_ISSUER} is not"));
            }
            (None, Some(_)) => {
                return Err(format!("{OIDC_ISSUER} is set but {PUBLIC_ORIGIN} is not"));
            }
        };
        for (name, value) in [(PUBLIC_ORIGIN, &origin), (OIDC_ISSUER, &issuer)] {
            if value.is_empty() {
                return Err(format!(
                    "{name} is set but empty; unset it or give it a value"
                ));
            }
        }
        let mode = match tiers.as_deref() {
            None | Some("off") => TierMode::Off,
            Some("required") => TierMode::Required,
            Some(_) => return Err(format!("{TIER_SCOPES} must be `off` or `required`")),
        };
        let origin = PublicOrigin::parse(&origin).map_err(|e| format!("{PUBLIC_ORIGIN}: {e}"))?;
        Protected::new(&origin, &issuer, mode)
            .map(Some)
            .map_err(|e| match e {
                ProtectedError::Metadata(_) => format!("{OIDC_ISSUER}: {e}"),
                _ => format!("{PUBLIC_ORIGIN}: {e}"),
            })
    }
}
