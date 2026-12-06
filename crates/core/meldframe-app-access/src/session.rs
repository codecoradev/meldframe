//! `GET /v1/session`: who is signed in. The body is `SessionInfo` of `meldframe-protocol`, `{"workspace": "ws_...",
//! "actor": "person:per_...", "tiers": ["read", ...]}`: the server sends no name, no time and no cookie, so the screen
//! shows the ids in place of names (they have a fixed, safe shape). The ids must have the shape this crate checks; a field
//! no one here knows is ignored, and the tiers are the server's word for what the session may reach, which this crate
//! does not use.

use crate::ids::{is_person_id, is_workspace_id};
use crate::json;
use meldframe_app_model::SessionState;
use meldframe_text::PERSON_PREFIX;
use serde_json::Value;

/// The signed-in state a 200 body stands for, or `None` for a body that is not the server's.
pub(crate) fn read(body: &str) -> Option<SessionState> {
    let body = json::parse(body)?;
    let body: &json::Object = match &body {
        Value::Object(o) => o,
        _ => return None,
    };
    let workspace = json::text(body, "workspace")?;
    let actor = json::text(body, "actor")?;
    let person = actor.strip_prefix(PERSON_PREFIX)?;
    if !is_person_id(person) || !is_workspace_id(workspace) {
        return None;
    }
    Some(SessionState::SignedIn {
        actor: actor.to_owned(),
        name: person.to_owned(),
        workspace_name: workspace.to_owned(),
        person_id: person.to_owned(),
        workspace_id: workspace.to_owned(),
    })
}
