//! `GET /v1/approvals`: the approvals waiting for the person. The body is `{"approvals": [...]}` (or the bare list), each
//! row `{id, actor, file, kind, nodeId, state, createdAt, expiresAt}` with times in milliseconds; never a command, a name
//! or a text. A field no one here knows is ignored.
//!
//! Which rows show (the rule of this file): the ones whose state is `pending` and whose `expiresAt` is after the clock the
//! answer came with, so an approval that nobody answered for 15 minutes is gone from the screen at its time, whether the
//! server has said so or not; oldest first; at most 100. A row whose actor, file, kind or node cleans to nothing is not
//! shown (it cannot be shown safely). A body that is not the server's (a field of the wrong type, an id of the wrong shape, a
//! time past 2^53 - 1, more than 100 rows) is a failed read.

use crate::ids::is_approval_id;
use crate::json;
use crate::order::sort_by;
use meldframe_app_model::{ActorView, ApprovalDecision, ApprovalRow, MAX_SAFE_INT};
use meldframe_text::{MAX_ACTOR, MAX_FILE_NAME, MAX_NODE_REF, identifier};
use serde_json::Value;

/// The most approvals the server lists, and the most the screen holds.
pub const MAX_ROWS: usize = 100;
/// The longest kind word kept, in bytes.
const MAX_KIND: usize = 64;

/// One row of the body, as the server wrote it.
struct Raw<'a> {
    id: &'a str,
    actor: &'a str,
    file: &'a str,
    kind: &'a str,
    node_id: &'a str,
    state: &'a str,
    created_at: u64,
    expires_at: u64,
}

/// A row of the body, or `None` when a field is missing or has the wrong type, the id has the wrong shape or a time is past
/// 2^53 - 1.
fn raw(v: &Value) -> Option<Raw<'_>> {
    let o = v.as_object()?;
    let raw = Raw {
        id: json::text(o, "id")?,
        actor: json::text(o, "actor")?,
        file: json::text(o, "file")?,
        kind: json::text(o, "kind")?,
        node_id: json::text(o, "nodeId")?,
        state: json::text(o, "state")?,
        created_at: json::number(o, "createdAt")?,
        expires_at: json::number(o, "expiresAt")?,
    };
    let safe = raw.created_at <= MAX_SAFE_INT && raw.expires_at <= MAX_SAFE_INT;
    (is_approval_id(raw.id) && safe).then_some(raw)
}

/// The answers a row offers: Approve once and Deny, none while one is out. There is no third (U7).
pub fn buttons(busy: bool) -> Vec<ApprovalDecision> {
    if busy {
        Vec::new()
    } else {
        vec![ApprovalDecision::Approve, ApprovalDecision::Deny]
    }
}

/// Whether a row is still to be shown at `now_ms`: it expires at its time.
pub fn live(row: &ApprovalRow, now_ms: u64) -> bool {
    row.expires_at_ms > now_ms
}

fn row(raw: &Raw, now_ms: u64, old: &[ApprovalRow]) -> Option<ApprovalRow> {
    if raw.state != "pending" || raw.expires_at <= now_ms {
        return None;
    }
    let actor = identifier(raw.actor, MAX_ACTOR, MAX_ACTOR);
    let file = identifier(raw.file, MAX_FILE_NAME, MAX_FILE_NAME);
    let kind = identifier(raw.kind, MAX_KIND, MAX_KIND);
    let node_id = identifier(raw.node_id, MAX_NODE_REF, MAX_NODE_REF);
    if [&actor, &file, &kind, &node_id]
        .iter()
        .any(|s| s.is_empty())
    {
        return None;
    }
    let busy = old.iter().any(|o| o.id == raw.id && o.busy);
    Some(ApprovalRow {
        actor: ActorView::of(&actor),
        file,
        kind,
        node_id,
        created_at_ms: raw.created_at,
        expires_at_ms: raw.expires_at,
        busy,
        can: buttons(busy),
        id: raw.id.to_owned(),
    })
}

/// The rows to show for a 200 body at `now_ms`, with the decisions still out carried over from `old`. `None` for a body that
/// is not the server's.
pub(crate) fn read(body: &str, now_ms: u64, old: &[ApprovalRow]) -> Option<Vec<ApprovalRow>> {
    let body = json::parse(body)?;
    let items = json::list(&body, "approvals")?;
    if items.len() > MAX_ROWS {
        return None;
    }
    // One pass over a list that is built fresh: a row that is not the server's ends the read, and nothing is kept.
    let mut rows: Vec<ApprovalRow> = Vec::new();
    for item in items {
        let raw = raw(item)?;
        if rows.iter().all(|r| r.id != raw.id) {
            rows.extend(row(&raw, now_ms, old));
        }
    }
    sort_by(&mut rows, |a, b| {
        (a.created_at_ms, &a.id) > (b.created_at_ms, &b.id)
    });
    Some(rows)
}
