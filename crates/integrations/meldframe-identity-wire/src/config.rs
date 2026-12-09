//! What the operator tells the server about sign-in, read once at start (ADR-0022, slice 13a).
//!
//! - `MELDFRAME_PUBLIC_ORIGIN`, `MELDFRAME_OIDC_ISSUER`, `MELDFRAME_TIER_SCOPES`: the protected resource of slice 15b
//!   (`meldframe_http_agents::Protected`), read by the same function, so the words of its errors do not change.
//! - `MELDFRAME_OIDC_CLIENT_ID`: the confidential client of the web sign-in at the provider. Required.
//! - `MELDFRAME_OIDC_CLIENT_SECRET` or `MELDFRAME_OIDC_CLIENT_SECRET_FILE` (a path; one trailing line break is
//!   dropped): its secret. Exactly one of the two. The secret comes from the environment or a file and never from the
//!   command line; nothing here prints it, and no error repeats a value.
//! - `MELDFRAME_SIGNUP`: `allow-list` (the default: only subjects named by `meldframe-server admin allow-subject`) or
//!   `open` (anyone the provider admits, while there are fewer than [`OPEN_SIGNUP_CAP`] people).
//!
//! None of the first four set means no sign-in, and the host decides whether a development build may go on with
//! development tokens. Any of them set means all four are needed: a half configuration stops the start and the message
//! names the variable, because a server that came up with a guessed or missing part would serve a sign-in that cannot
//! work. The redirect address the provider must have registered is `<MELDFRAME_PUBLIC_ORIGIN>/v1/auth/callback`.

use meldframe_auth::PublicOrigin;
use meldframe_http_agents::{OIDC_ISSUER, PUBLIC_ORIGIN, Protected};
use meldframe_http_oidc::{CALLBACK_PATH, Settings, SettingsError};
use meldframe_identity::SignupPolicy;
use std::io::Read;

/// The variable that names the client at the provider.
pub const CLIENT_ID: &str = "MELDFRAME_OIDC_CLIENT_ID";
/// The variable that holds the client secret.
pub const CLIENT_SECRET: &str = "MELDFRAME_OIDC_CLIENT_SECRET";
/// The variable that names a file that holds the client secret.
pub const CLIENT_SECRET_FILE: &str = "MELDFRAME_OIDC_CLIENT_SECRET_FILE";
/// The variable that says who may sign up.
pub const SIGNUP: &str = "MELDFRAME_SIGNUP";
/// The most `exp - iat` an ID token from the provider may carry, in seconds. Unset: the crate's
/// recommended one hour. A provider that issues longer ID tokens (better-auth's default is 10 hours)
/// names what it does here, and the sign-in accepts its tokens.
pub const ID_TOKEN_TTL_S: &str = "MELDFRAME_OIDC_ID_TOKEN_TTL_S";

/// The most people an `open` sign-up admits (ADR-0022, owner question 7).
pub const OPEN_SIGNUP_CAP: usize = 50;

/// The longest secret file read: the secret itself is at most 1,024 bytes (`meldframe_http_oidc::MAX_SECRET`).
const MAX_SECRET_FILE: u64 = 2048;

/// Everything the assembly needs from the operator. See the module documentation.
#[derive(Debug, Clone)]
pub struct Config {
    /// The resource `/mcp` is, and the issuer and tier words of its tokens.
    pub protected: Protected,
    /// The origin the editor and the API are served from: it names the cookies and a `POST` must come from it.
    pub origin: PublicOrigin,
    /// The OIDC client's settings: the issuer, the client, its secret and the callback address.
    pub oidc: Settings,
    /// Who may sign up.
    pub signup: SignupPolicy,
}

impl Config {
    /// The configuration of the process environment: `None` when no sign-in variable is set, an error that names the
    /// variable when the set is half or a value is wrong. A value that is not text becomes replacement characters,
    /// which none of the variables accepts.
    pub fn from_env() -> Result<Option<Config>, String> {
        Self::from_lookup(
            |name| std::env::var_os(name).map(|v| v.to_string_lossy().into_owned()),
            read_secret_file,
        )
    }

    /// The configuration that `get` (the variable's text by name) and `read` (the text of a secret file by path)
    /// describe. Tests pass a map and a closure and leave the process alone.
    pub fn from_lookup(
        get: impl Fn(&str) -> Option<String>,
        read: impl Fn(&str) -> Result<String, ()>,
    ) -> Result<Option<Config>, String> {
        let Some(protected) = Protected::from_lookup(&get)? else {
            // No origin and no issuer: nothing that is set for sign-in may stand alone.
            for name in [CLIENT_ID, CLIENT_SECRET, CLIENT_SECRET_FILE, SIGNUP] {
                if get(name).is_some() {
                    return Err(format!(
                        "{name} is set but {PUBLIC_ORIGIN} and {OIDC_ISSUER} are not; set both, or unset it"
                    ));
                }
            }
            return Ok(None);
        };
        // `Protected` checked both; they are set and valid.
        let origin_text = get(PUBLIC_ORIGIN).unwrap_or_default();
        let issuer = get(OIDC_ISSUER).unwrap_or_default();
        let origin =
            PublicOrigin::parse(&origin_text).map_err(|e| format!("{PUBLIC_ORIGIN}: {e}"))?;
        let client_id = get(CLIENT_ID).ok_or_else(|| {
            format!("{PUBLIC_ORIGIN} and {OIDC_ISSUER} are set but {CLIENT_ID} is not")
        })?;
        let secret = secret(&get, &read)?;
        let redirect = format!("{}{CALLBACK_PATH}", origin.as_str());
        let lifetime = match get(ID_TOKEN_TTL_S).as_deref() {
            None => None,
            Some(text) => Some(text.parse::<u64>().map_err(|_| {
                format!("{ID_TOKEN_TTL_S}: {text} is not a whole number of seconds")
            })?),
        };
        let oidc = Settings::new(&issuer, &client_id, &secret, &redirect)
            .and_then(|s| match lifetime {
                None => Ok(s),
                Some(secs) => s.id_token_lifetime_secs(secs),
            })
            .map_err(|e| match e {
                SettingsError::Issuer | SettingsError::Https => format!("{OIDC_ISSUER}: {e}"),
                SettingsError::ClientId => format!("{CLIENT_ID}: {e}"),
                SettingsError::IdTokenLifetime => format!("{ID_TOKEN_TTL_S}: {e}"),
                // The variable the operator has to fix is the one the secret came from.
                SettingsError::Secret if get(CLIENT_SECRET_FILE).is_some() => {
                    format!("{CLIENT_SECRET_FILE}: the secret in the file is not acceptable: {e}")
                }
                SettingsError::Secret => format!("{CLIENT_SECRET}: {e}"),
                _ => format!("{PUBLIC_ORIGIN}: {e}"),
            })?;
        let signup = match get(SIGNUP).as_deref() {
            None | Some("allow-list") => SignupPolicy::Allowlist,
            Some("open") => SignupPolicy::Open {
                max_people: OPEN_SIGNUP_CAP,
            },
            Some(_) => return Err(format!("{SIGNUP} must be `allow-list` or `open`")),
        };
        Ok(Some(Config {
            protected,
            origin,
            oidc,
            signup,
        }))
    }
}

/// The client secret: the variable, or the file it names; exactly one.
fn secret(
    get: &impl Fn(&str) -> Option<String>,
    read: &impl Fn(&str) -> Result<String, ()>,
) -> Result<String, String> {
    match (get(CLIENT_SECRET), get(CLIENT_SECRET_FILE)) {
        (Some(_), Some(_)) => Err(format!(
            "{CLIENT_SECRET} and {CLIENT_SECRET_FILE} are both set; set one"
        )),
        (None, None) => Err(format!(
            "{PUBLIC_ORIGIN} and {OIDC_ISSUER} are set but neither {CLIENT_SECRET} nor {CLIENT_SECRET_FILE} is"
        )),
        (Some(text), None) => Ok(text),
        (None, Some(path)) if path.is_empty() => Err(format!(
            "{CLIENT_SECRET_FILE} is set but empty; unset it or give it a path"
        )),
        (None, Some(path)) => {
            let text = read(&path)
                .map_err(|()| format!("{CLIENT_SECRET_FILE}: the file cannot be read"))?;
            let text = text.strip_suffix('\n').unwrap_or(&text);
            Ok(text.strip_suffix('\r').unwrap_or(text).to_owned())
        }
    }
}

/// The text of the secret file at `path`, at most [`MAX_SECRET_FILE`] bytes: a file that is longer is no secret.
fn read_secret_file(path: &str) -> Result<String, ()> {
    let file = std::fs::File::open(path).map_err(|_| ())?;
    let mut text = String::new();
    // One byte past the limit, so a file over it is told apart from one at it.
    file.take(MAX_SECRET_FILE + 1)
        .read_to_string(&mut text)
        .map_err(|_| ())?;
    if text.len() as u64 > MAX_SECRET_FILE {
        return Err(());
    }
    Ok(text)
}
