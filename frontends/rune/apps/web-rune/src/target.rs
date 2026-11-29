//! What a page that connects to a server opens: the file and the actor its address names (`?file=file_dev&actor=agent:dev`),
//! with the defaults of the desktop client. The address is typed by a person or a link, so each is checked against the id
//! charset of the protocol before anything is requested with it. The token is not here: the page never holds one (the page's
//! server adds it, see `scripts/serve.mjs`).
//!
//! Known limit: the actor must be the actor of the token the page's server adds. The app layer confirms one of its own ops only
//! when the event carries its actor, so with another actor every op of the page stays unconfirmed and is sent again after each
//! reconnect (the server applies a key once, so nothing is applied twice, but the app shows the edit as not yet saved). The page
//! cannot check this when it starts: no REST route reports the actor of a token (`whoami` is a tool of the MCP route, which the
//! proxy does not forward; it forwards `/v1` only).

use meldframe_protocol::valid_id;

/// The file a development server is seeded with.
pub const DEFAULT_FILE: &str = "file_dev";
/// The actor of the development token (`MELDFRAME_DEV_TOKENS` of `just dev`).
pub const DEFAULT_ACTOR: &str = "agent:dev";
/// The longest file name or actor the page takes.
pub const MAX_NAME: usize = 128;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Target {
    pub file: String,
    pub actor: String,
}

/// The target of an address: `None` or an empty value is the default, anything else must be a protocol id.
pub fn target(file: Option<&str>, actor: Option<&str>) -> Result<Target, String> {
    let pick = |value: Option<&str>, default: &str, what: &str| match value {
        None | Some("") => Ok(default.to_string()),
        // A name of only dots passes the id charset, but a browser reads `/v1/files/..` (and `%2e%2e`, which URL parsing treats the
        // same) as the parent path, so it can never be addressed.
        Some(v) if valid_id(v, MAX_NAME) && !v.bytes().all(|b| b == b'.') => Ok(v.to_string()),
        Some(_) => Err(format!(
            "the {what} in the address is not a name: use letters, digits and _ - : . (not only dots) up to {MAX_NAME} characters"
        )),
    };
    Ok(Target {
        file: pick(file, DEFAULT_FILE, "file")?,
        actor: pick(actor, DEFAULT_ACTOR, "actor")?,
    })
}
