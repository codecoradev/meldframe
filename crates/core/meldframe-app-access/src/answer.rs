//! The answers of the server, read where they enter the app layer. A body that is not the server's (a proxy's page, a field
//! of the wrong type or out of bound) is a failed read with the code `unavailable`, and the rows stay as they were. A `401`
//! on any route means the sign-in session ended: nothing is held after it. An answer to a read or a decision that comes
//! while nobody is signed in is stale and changes nothing.

use crate::code::error_code;
use crate::grants::settle;
use crate::out::{Out, fetch_approvals, fetch_grants, fetch_open, signed_in, signed_out};
use crate::{approvals, grants, session};
use meldframe_app_model::{AccessAnswer, AccessState, GrantAction, SessionState};

/// Whether a status is a success of a decision (`200`, or `204` for a delete).
fn done(status: u16) -> bool {
    matches!(status, 200 | 204)
}

/// Whether a refused decision names a row that is not there or not in the state it was shown in.
fn stale(status: u16) -> bool {
    matches!(status, 404 | 409 | 410)
}

/// Take an answer.
pub(crate) fn take(s: &mut AccessState, answer: AccessAnswer, out: &mut Out) {
    match answer {
        AccessAnswer::Session {
            status,
            body,
            now_ms,
        } => session_answer(s, status, &body, now_ms, out),
        AccessAnswer::SignOut { status, .. } if done(status) || status == 401 => signed_out(s),
        AccessAnswer::SignOut { body, .. } => out.refuse(&error_code(&body)),
        _ if !signed_in(s) => {}
        AccessAnswer::Grants { status, body } => grants_answer(s, status, &body),
        AccessAnswer::Grant {
            id,
            action,
            status,
            body,
        } => grant_answer(s, &id, action, status, &body, out),
        AccessAnswer::Approvals {
            now_ms,
            status,
            body,
        } => approvals_answer(s, now_ms, status, &body),
        AccessAnswer::Approval {
            id, status, body, ..
        } => approval_answer(s, &id, status, &body, out),
    }
}

fn session_answer(s: &mut AccessState, status: u16, body: &str, now_ms: u64, out: &mut Out) {
    if status == 401 {
        return signed_out(s);
    }
    let read = (status == 200).then(|| session::read(body)).flatten();
    match read {
        Some(now) => {
            // Another person than the one the screens were read for: nothing of theirs stays.
            let same = matches!((&s.session, &now), (SessionState::SignedIn { person_id: a, .. }, SessionState::SignedIn { person_id: b, .. }) if a == b);
            if !same {
                s.agents.rows.clear();
                s.agents.loaded = false;
                s.approvals.rows.clear();
                s.approvals.loaded = false;
            }
            s.session = now;
            // The lists a badge shows follow the sign-in: one read now, then the clock arms the period in force (`clock::tick`
            // keeps the person read on it, open screen or not).
            fetch_open(s, out);
            s.clock.poll_at_ms = Some(now_ms.saturating_add(crate::clock::period(s)));
        }
        // A failed look at the session does not sign out a person who is signed in: a `401` does that.
        None if signed_in(s) => {}
        None => {
            let code = if status == 200 {
                "unavailable".into()
            } else {
                error_code(body)
            };
            s.session = SessionState::Unavailable { code };
        }
    }
}

fn grants_answer(s: &mut AccessState, status: u16, body: &str) {
    s.agents.loading = false;
    if status == 401 {
        return signed_out(s);
    }
    let rows = (status == 200)
        .then(|| grants::read(body, &s.agents.rows))
        .flatten();
    match rows {
        Some(rows) => {
            s.agents.rows = rows;
            s.agents.loaded = true;
            s.agents.error = None;
        }
        None => s.agents.error = Some(error_code(body)),
    }
}

fn grant_answer(
    s: &mut AccessState,
    id: &str,
    action: GrantAction,
    status: u16,
    body: &str,
    out: &mut Out,
) {
    if status == 401 {
        return signed_out(s);
    }
    if let Some(row) = s.agents.rows.iter_mut().find(|r| r.id == id) {
        row.busy = false;
        settle(row);
    }
    if done(status) {
        s.agents.error = None;
        fetch_grants(s, out);
        // Ending a grant denies its pending approvals at the server (ADR-0022): read them again.
        if action == GrantAction::Revoke && (s.approvals.open || s.approvals.loaded) {
            fetch_approvals(s, out);
        }
        return;
    }
    out.refuse(&error_code(body));
    if stale(status) {
        fetch_grants(s, out);
    }
}

fn approvals_answer(s: &mut AccessState, now_ms: u64, status: u16, body: &str) {
    s.approvals.loading = false;
    if status == 401 {
        return signed_out(s);
    }
    // The answer brings the clock it came at; time never goes back here, so a late answer cannot revive an expired row.
    let now = now_ms.max(s.clock.now_ms);
    s.clock.now_ms = now;
    let rows = (status == 200)
        .then(|| approvals::read(body, now, &s.approvals.rows))
        .flatten();
    match rows {
        Some(rows) => {
            s.approvals.rows = rows;
            s.approvals.loaded = true;
            s.approvals.error = None;
        }
        None => s.approvals.error = Some(error_code(body)),
    }
}

fn approval_answer(s: &mut AccessState, id: &str, status: u16, body: &str, out: &mut Out) {
    if status == 401 {
        return signed_out(s);
    }
    let gone = done(status) || stale(status);
    if gone {
        s.approvals.rows.retain(|r| r.id != id);
    } else if let Some(row) = s.approvals.rows.iter_mut().find(|r| r.id == id) {
        row.busy = false;
        row.can = approvals::buttons(false);
    }
    if !done(status) {
        out.refuse(&error_code(body));
    }
    if gone {
        fetch_approvals(s, out);
    }
}
