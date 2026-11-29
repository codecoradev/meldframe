//! What a page that connects to a server opens: the file and the actor its address names (`?file=file_dev&actor=agent:dev`),
//! with the defaults of the desktop client. The address is typed by a person or a link, so each is checked against the id
//! charset of the protocol before anything is requested with it. The token is not here: the page never holds one (the page's
//! server adds it, see `scripts/serve.mjs`), and the actor is only how the app tells its own events from another actor's, so a
//! wrong one makes the app treat its own changes as someone else's, never gives it more.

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
        Some(v) if valid_id(v, MAX_NAME) => Ok(v.to_string()),
        Some(_) => Err(format!(
            "the {what} in the address is not a name: use letters, digits and _ - : . up to {MAX_NAME} characters"
        )),
    };
    Ok(Target {
        file: pick(file, DEFAULT_FILE, "file")?,
        actor: pick(actor, DEFAULT_ACTOR, "actor")?,
    })
}
