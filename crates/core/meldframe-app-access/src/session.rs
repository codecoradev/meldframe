//! `GET /v1/session`: who is signed in. The body is `{"person": {"id", "name"?}, "workspace": {"id", "name"?}}`; the ids must
//! have the shape this crate checks, and the names are made safe to show and capped (rule U9, 128 characters), with the id
//! shown in place of a name that is missing or cleans to nothing. A field no one here knows is ignored.

use crate::ids::{is_person_id, is_workspace_id};
use meldframe_app_model::SessionState;
use meldframe_text::{MAX_ACTOR, PERSON_PREFIX, label};
use serde::Deserialize;

#[derive(Deserialize)]
struct Who {
    id: String,
    #[serde(default)]
    name: Option<String>,
}

#[derive(Deserialize)]
struct Body {
    person: Who,
    workspace: Who,
}

/// A name for people to read: the safe text of what the server sent, else the id (which has a fixed, safe shape).
fn shown(name: Option<&str>, id: &str) -> String {
    let clean = name.map(|n| label(n, MAX_ACTOR)).unwrap_or_default();
    if clean.is_empty() {
        id.to_owned()
    } else {
        clean
    }
}

/// The signed-in state a 200 body stands for, or `None` for a body that is not the server's.
pub(crate) fn read(body: &str) -> Option<SessionState> {
    let b: Body = serde_json::from_str(body).ok()?;
    if !is_person_id(&b.person.id) || !is_workspace_id(&b.workspace.id) {
        return None;
    }
    Some(SessionState::SignedIn {
        actor: format!("{PERSON_PREFIX}{}", b.person.id),
        name: shown(b.person.name.as_deref(), &b.person.id),
        workspace_name: shown(b.workspace.name.as_deref(), &b.workspace.id),
        person_id: b.person.id,
        workspace_id: b.workspace.id,
    })
}
