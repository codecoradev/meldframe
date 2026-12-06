//! `GET /v1/grants`: the grants of the person's workspace as rows of the Connected agents screen. The body is
//! `{"grants": [...]}` (or the bare list), each row `{id, label, state, tierCap, createdAtMs, lastUsedMs?, revokedAtMs?,
//! revokeReason?, idpRevoke?}`; a field no one here knows is ignored.
//!
//! A row the app does not understand grants nothing extra and shows nothing: an unknown `state` leaves the row out, an
//! unknown tier word counts for nothing and an empty cap reads as Read only (ADR-0022, G5), an unknown reason or revoke
//! word reads as the one that offers no button. A body that is not the server's (a field of the wrong type, an id of the
//! wrong shape, a time past 2^53 - 1, more rows than the server keeps) is a failed read.

use crate::ids::is_grant_id;
use crate::json::{self, by_word};
use crate::order::sort_by;
use crate::words::{lines, tiers};
use meldframe_app_model::{
    ActorView, GrantAction, GrantRow, GrantStatus, IdpRevoke, MAX_SAFE_INT, RevokeInfo,
    RevokeReason, Tier,
};
use meldframe_text::{AGENT_PREFIX, label};
use serde_json::Value;
use std::cmp::Reverse;

/// The most rows an answer may hold: 100 grants of a workspace that are pending or active, and the ended ones kept beside them.
pub const MAX_ROWS: usize = 200;
/// The longest label of a client, in characters (the identity store's own limit).
pub const MAX_LABEL: usize = 128;

/// One row of the body, as the server wrote it.
struct Raw<'a> {
    id: &'a str,
    label: Option<&'a str>,
    state: &'a str,
    /// The tiers the cap names, in the order of the tiers.
    cap: Vec<Tier>,
    created_at_ms: u64,
    last_used_ms: Option<u64>,
    revoked_at_ms: Option<u64>,
    revoke_reason: Option<&'a str>,
    idp_revoke: Option<&'a str>,
}

/// The tiers a cap names, in the order of the tiers; a word that is not a tier counts for nothing, and none at all is
/// Read only. The cap is a list of words or one text of words with commas; anything else is not the server's.
fn cap_of(v: &Value) -> Option<Vec<Tier>> {
    let named = |w: &str| match v {
        Value::Array(l) => l.iter().any(|x| x.as_str() == Some(w)),
        Value::String(t) => t.split(',').any(|x| x == w),
        _ => false,
    };
    match v {
        Value::Array(l) if l.iter().all(Value::is_string) => {}
        Value::String(_) => {}
        _ => return None,
    }
    let mut cap = tiers(&|_, w| named(w));
    if cap.is_empty() {
        cap.push(Tier::Read);
    }
    Some(cap)
}

/// A row of the body, or `None` when a field has the wrong type, the id has the wrong shape or a time is past 2^53 - 1.
fn raw(v: &Value) -> Option<Raw<'_>> {
    let o = v.as_object()?;
    let raw = Raw {
        id: json::text(o, "id")?,
        label: json::opt_text(o, "label").ok()?,
        state: json::text(o, "state")?,
        cap: cap_of(json::field(o, "tierCap")?)?,
        created_at_ms: json::number(o, "createdAtMs")?,
        last_used_ms: json::opt_number(o, "lastUsedMs").ok()?,
        revoked_at_ms: json::opt_number(o, "revokedAtMs").ok()?,
        revoke_reason: json::opt_text(o, "revokeReason").ok()?,
        idp_revoke: json::opt_text(o, "idpRevoke").ok()?,
    };
    let times = [Some(raw.created_at_ms), raw.last_used_ms, raw.revoked_at_ms];
    let safe = times.into_iter().flatten().all(|t| t <= MAX_SAFE_INT);
    (is_grant_id(raw.id) && safe).then_some(raw)
}

fn status_of(word: &str) -> Option<GrantStatus> {
    by_word(
        &[
            ("pending", GrantStatus::Pending),
            ("active", GrantStatus::Active),
            ("revoked", GrantStatus::Revoked),
        ],
        Some(word),
    )
}

fn revoke_of(raw: &Raw) -> RevokeInfo {
    let reason = by_word(
        &[
            ("denied", RevokeReason::Denied),
            ("person_disabled", RevokeReason::PersonDisabled),
        ],
        raw.revoke_reason,
    );
    let idp = by_word(
        &[
            ("queued", IdpRevoke::Queued),
            ("confirmed", IdpRevoke::Confirmed),
            ("failed", IdpRevoke::Failed),
            ("cancelled", IdpRevoke::Cancelled),
        ],
        raw.idp_revoke,
    );
    RevokeInfo {
        reason: reason.unwrap_or(RevokeReason::Revoked),
        idp: idp.unwrap_or(IdpRevoke::None),
    }
}

/// The buttons a grant has: Approve and Deny for a pending one, Revoke for an active one, Allow again for an ended one
/// and, when the revoke at the identity provider gave up, Retry. None while a decision is out.
pub fn buttons(status: GrantStatus, revoke: Option<RevokeInfo>, busy: bool) -> Vec<GrantAction> {
    if busy {
        return Vec::new();
    }
    match status {
        GrantStatus::Pending => vec![GrantAction::Approve, GrantAction::Deny],
        GrantStatus::Active => vec![GrantAction::Revoke],
        GrantStatus::Revoked if revoke.is_some_and(|r| r.idp == IdpRevoke::Failed) => {
            vec![GrantAction::AllowAgain, GrantAction::RetryRevoke]
        }
        GrantStatus::Revoked => vec![GrantAction::AllowAgain],
    }
}

/// Whether the person picks the cap of a grant in this status (Approve and Allow again take it).
pub fn choosable(status: GrantStatus) -> bool {
    status != GrantStatus::Active
}

/// Rebuild the derived parts of a row (`can`, `lines`) after `chosen`, `busy` or the status changed.
pub fn settle(row: &mut GrantRow) {
    row.can = buttons(row.status, row.revoke, row.busy);
    let view = if choosable(row.status) {
        &row.chosen
    } else {
        &row.cap
    };
    row.lines = lines(view, choosable(row.status));
}

fn row(raw: Raw, old: Option<&GrantRow>) -> Option<GrantRow> {
    let status = status_of(raw.state)?;
    let named = raw.label.map(|l| label(l, MAX_LABEL)).unwrap_or_default();
    // What the person was picking carries over while the row stays one whose cap is picked; else Read only (an active
    // row shows the cap it holds).
    let chosen = match old {
        Some(o) if choosable(status) && choosable(o.status) => o.chosen.clone(),
        _ => vec![Tier::Read],
    };
    let revoke = (status == GrantStatus::Revoked).then(|| revoke_of(&raw));
    let mut r = GrantRow {
        actor: ActorView::of(&format!("{AGENT_PREFIX}{}", raw.id)),
        label: if named.is_empty() {
            raw.id.to_owned()
        } else {
            named
        },
        status,
        chosen,
        cap: raw.cap,
        lines: Vec::new(),
        created_at_ms: raw.created_at_ms,
        last_used_at_ms: raw.last_used_ms,
        revoked_at_ms: raw.revoked_at_ms,
        revoke,
        can: Vec::new(),
        busy: old.is_some_and(|o| o.busy),
        id: raw.id.to_owned(),
    };
    settle(&mut r);
    Some(r)
}

fn rank(s: GrantStatus) -> u8 {
    match s {
        GrantStatus::Pending => 0,
        GrantStatus::Active => 1,
        GrantStatus::Revoked => 2,
    }
}

/// The rows of a 200 body, in the order of the screen (pending, active, ended; the newest first in each), with what the
/// person was picking and the decisions that are still out carried over from `old`. `None` for a body that is not the
/// server's.
pub(crate) fn read(body: &str, old: &[GrantRow]) -> Option<Vec<GrantRow>> {
    let body = json::parse(body)?;
    let items = json::list(&body, "grants")?;
    if items.len() > MAX_ROWS {
        return None;
    }
    // One pass over a list that is built fresh: a row that is not the server's ends the read, and nothing is kept.
    let mut rows: Vec<GrantRow> = Vec::new();
    for item in items {
        let raw = raw(item)?;
        if rows.iter().any(|r| r.id == raw.id) {
            continue;
        }
        let before = old.iter().find(|o| o.id == raw.id);
        rows.extend(row(raw, before));
    }
    sort_by(&mut rows, |a, b| {
        (rank(a.status), Reverse(a.created_at_ms), &a.id)
            > (rank(b.status), Reverse(b.created_at_ms), &b.id)
    });
    Some(rows)
}
