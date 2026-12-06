//! `GET /v1/session`: who is signed in. The body is `{"person": {"id", "name"?}, "workspace": {"id", "name"?}}`; the ids must
//! have the shape this crate checks, and the names are made safe to show and capped (rule U9, 128 characters), with the id
//! shown in place of a name that is missing or cleans to nothing. A field no one here knows is ignored.

use crate::ids::{is_person_id, is_workspace_id};
use crate::json;
use meldframe_app_model::SessionState;
use meldframe_text::{MAX_ACTOR, PERSON_PREFIX, label};
use serde_json::Value;

/// A name for people to read: the safe text of what the server sent, else the id (which has a fixed, safe shape).
fn shown(name: Option<&str>, id: &str) -> String {
    let clean = name.map(|n| label(n, MAX_ACTOR)).unwrap_or_default();
    if clean.is_empty() {
        id.to_owned()
    } else {
        clean
    }
}

/// The id and the name of `person` or `workspace`, or `None` when the member is not an object with a text for an id.
fn who<'a>(body: &'a json::Object, key: &str) -> Option<(&'a str, Option<&'a str>)> {
    let o = json::field(body, key)?.as_object()?;
    Some((json::text(o, "id")?, json::opt_text(o, "name").ok()?))
}

/// The signed-in state a 200 body stands for, or `None` for a body that is not the server's.
pub(crate) fn read(body: &str) -> Option<SessionState> {
    let body = json::parse(body)?;
    let body: &json::Object = match &body {
        Value::Object(o) => o,
        _ => return None,
    };
    let (person, person_name) = who(body, "person")?;
    let (workspace, workspace_name) = who(body, "workspace")?;
    if !is_person_id(person) || !is_workspace_id(workspace) {
        return None;
    }
    Some(SessionState::SignedIn {
        actor: format!("{PERSON_PREFIX}{person}"),
        name: shown(person_name, person),
        workspace_name: shown(workspace_name, workspace),
        person_id: person.to_owned(),
        workspace_id: workspace.to_owned(),
    })
}
