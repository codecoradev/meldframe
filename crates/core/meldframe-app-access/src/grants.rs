//! `GET /v1/grants`: the grants of the person's workspace as rows of the Connected agents screen. The body is
//! `{"grants": [...]}` (or the bare list), each row `{id, label, state, tierCap, createdAtMs, lastUsedMs?, revokedAtMs?,
//! revokeReason?, idpRevoke?}`; a field no one here knows is ignored.
//!
//! A row the app does not understand grants nothing extra and shows nothing: an unknown `state` leaves the row out, an
//! unknown tier word counts for nothing and an empty cap reads as Read only (ADR-0022, G5), an unknown reason or revoke
//! word reads as the one that offers no button. A body that is not the server's (a field of the wrong type, an id of the
//! wrong shape, a time past 2^53 - 1, more rows than the server keeps) is a failed read.

use crate::ids::is_grant_id;
use crate::words::lines;
use meldframe_app_model::{
    ActorView, GrantAction, GrantRow, GrantStatus, IdpRevoke, MAX_SAFE_INT, RevokeInfo,
    RevokeReason, Tier,
};
use meldframe_text::{AGENT_PREFIX, label};
use serde::Deserialize;

/// The most rows an answer may hold: 100 grants of a workspace that are pending or active, and the ended ones kept beside them.
pub const MAX_ROWS: usize = 200;
/// The longest label of a client, in characters (the identity store's own limit).
pub const MAX_LABEL: usize = 128;

#[derive(Deserialize)]
#[serde(untagged)]
enum Caps {
    List(Vec<String>),
    Text(String),
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Raw {
    id: String,
    #[serde(default)]
    label: Option<String>,
    state: String,
    tier_cap: Caps,
    created_at_ms: u64,
    #[serde(default)]
    last_used_ms: Option<u64>,
    #[serde(default)]
    revoked_at_ms: Option<u64>,
    #[serde(default)]
    revoke_reason: Option<String>,
    #[serde(default)]
    idp_revoke: Option<String>,
}

#[derive(Deserialize)]
#[serde(untagged)]
enum Body {
    Wrapped { grants: Vec<Raw> },
    Bare(Vec<Raw>),
}

/// The word of a tier on the wire.
fn word(tier: Tier) -> &'static str {
    match tier {
        Tier::Read => "read",
        Tier::Change => "change",
        Tier::Delete => "delete",
    }
}

/// The tiers a cap names, in the order of the tiers; a word that is not a tier counts for nothing, and none at all is
/// Read only.
fn cap_of(caps: &Caps) -> Vec<Tier> {
    let words: Vec<&str> = match caps {
        Caps::List(l) => l.iter().map(String::as_str).collect(),
        Caps::Text(t) => t.split(',').collect(),
    };
    let mut cap: Vec<Tier> = [Tier::Read, Tier::Change, Tier::Delete]
        .into_iter()
        .filter(|t| words.contains(&word(*t)))
        .collect();
    if cap.is_empty() {
        cap.push(Tier::Read);
    }
    cap
}

fn status_of(word: &str) -> Option<GrantStatus> {
    Some(match word {
        "pending" => GrantStatus::Pending,
        "active" => GrantStatus::Active,
        "revoked" => GrantStatus::Revoked,
        _ => return None,
    })
}

fn revoke_of(raw: &Raw) -> RevokeInfo {
    let reason = match raw.revoke_reason.as_deref() {
        Some("denied") => RevokeReason::Denied,
        Some("person_disabled") => RevokeReason::PersonDisabled,
        _ => RevokeReason::Revoked,
    };
    let idp = match raw.idp_revoke.as_deref() {
        Some("queued") => IdpRevoke::Queued,
        Some("confirmed") => IdpRevoke::Confirmed,
        Some("failed") => IdpRevoke::Failed,
        Some("cancelled") => IdpRevoke::Cancelled,
        _ => IdpRevoke::None,
    };
    RevokeInfo { reason, idp }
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
    let status = status_of(&raw.state)?;
    let cap = cap_of(&raw.tier_cap);
    let named = raw
        .label
        .as_deref()
        .map(|l| label(l, MAX_LABEL))
        .unwrap_or_default();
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
            raw.id.clone()
        } else {
            named
        },
        status,
        chosen,
        cap,
        lines: Vec::new(),
        created_at_ms: raw.created_at_ms,
        last_used_at_ms: raw.last_used_ms,
        revoked_at_ms: raw.revoked_at_ms,
        revoke,
        can: Vec::new(),
        busy: old.is_some_and(|o| o.busy),
        id: raw.id,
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
    let raws = match serde_json::from_str::<Body>(body).ok()? {
        Body::Wrapped { grants } | Body::Bare(grants) => grants,
    };
    let times = |r: &Raw| {
        [Some(r.created_at_ms), r.last_used_ms, r.revoked_at_ms]
            .into_iter()
            .flatten()
            .all(|t| t <= MAX_SAFE_INT)
    };
    if raws.len() > MAX_ROWS || raws.iter().any(|r| !is_grant_id(&r.id) || !times(r)) {
        return None;
    }
    let mut rows: Vec<GrantRow> = Vec::new();
    for raw in raws {
        if rows.iter().any(|r| r.id == raw.id) {
            continue;
        }
        let before = old.iter().find(|o| o.id == raw.id);
        rows.extend(row(raw, before));
    }
    rows.sort_by(|a, b| {
        (rank(a.status), std::cmp::Reverse(a.created_at_ms), &a.id).cmp(&(
            rank(b.status),
            std::cmp::Reverse(b.created_at_ms),
            &b.id,
        ))
    });
    Some(rows)
}
