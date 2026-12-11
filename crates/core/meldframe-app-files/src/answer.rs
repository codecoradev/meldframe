//! The answers of the server, read where they enter the app layer. A body that is not the server's (a proxy's page, a field of the wrong
//! type or out of bound) is a failed read with the code `unavailable`, and the rows stay as they were. A `401` on any route means
//! nobody is signed in: the list is dropped. An answer for a request the page no longer waits for is stale and changes nothing.

use crate::out::{Out, signed_out};
use crate::read;
use crate::step::row;
use meldframe_app_access::error_code;
use meldframe_app_model::{Event, FilesAnswer, FilesState};

/// The most rows the page holds: the workspace's limit (ADR-0029).
pub const MAX_ROWS: usize = 500;

/// Take an answer.
pub(crate) fn take(s: &mut FilesState, answer: FilesAnswer, out: &mut Out) {
    let status = match &answer {
        FilesAnswer::Page { status, .. }
        | FilesAnswer::Created { status, .. }
        | FilesAnswer::Renamed { status, .. }
        | FilesAnswer::Deleted { status, .. } => *status,
    };
    if status == 401 {
        return signed_out(s);
    }
    match answer {
        FilesAnswer::Page {
            after,
            status,
            body,
        } => page(s, after.as_deref(), status, &body),
        FilesAnswer::Created { status, body } => created(s, status, &body, out),
        FilesAnswer::Renamed { id, status, body } => renamed(s, &id, status, &body, out),
        FilesAnswer::Deleted {
            id, status: 200, ..
        } => deleted(s, &id),
        FilesAnswer::Deleted { id, status, body } => delete_refused(s, &id, status, &body, out),
    }
}

fn page(s: &mut FilesState, after: Option<&str>, status: u16, body: &str) {
    // A page is taken only if the page is waiting for exactly it: a refresh that began meanwhile has dropped the wait.
    let first = after.is_none();
    let waiting = if first {
        s.loading
    } else {
        s.loading_more && s.cursor.as_deref() == after
    };
    if !waiting {
        return;
    }
    if first {
        s.loading = false;
    } else {
        s.loading_more = false;
    }
    let read = (status == 200)
        .then(|| read::page(body, s.current.as_deref()))
        .flatten();
    let Some(page) = read else {
        s.error = Some(error_code(body));
        return;
    };
    if first {
        s.rows = page.rows;
    } else {
        for row in page.rows {
            if !s.rows.iter().any(|r| r.id == row.id) {
                s.rows.push(row);
            }
        }
    }
    s.rows.truncate(MAX_ROWS);
    s.more = page.next.is_some();
    s.cursor = page.next;
    s.loaded = true;
    s.error = None;
}

fn refused(s: &mut FilesState, body: &str, out: &mut Out) {
    let code = error_code(body);
    out.events.push(Event::refused(&code));
    s.refusal = Some(code);
}

fn created(s: &mut FilesState, status: u16, body: &str, out: &mut Out) {
    if !s.creating {
        return;
    }
    s.creating = false;
    match (status, read::one(body, s.current.as_deref())) {
        (200 | 201, Some(row)) => {
            s.rows.retain(|r| r.id != row.id);
            s.rows.insert(0, row);
            s.rows.truncate(MAX_ROWS);
            s.refusal = None;
        }
        (200 | 201, None) => refused(s, "", out),
        _ => refused(s, body, out),
    }
}

fn renamed(s: &mut FilesState, id: &str, status: u16, body: &str, out: &mut Out) {
    let current = s.current.clone();
    // The edit that is open belongs to another row when a person began it while this answer was out: it stays, with its draft.
    let mine = s.renaming.as_deref() == Some(id);
    let Some(row) = row(s, id) else { return };
    row.busy = false;
    match (status, read::one(body, current.as_deref())) {
        (200, Some(new)) if new.id == id => {
            *row = new;
            if mine {
                s.renaming = None;
            }
            s.refusal = None;
        }
        (404, _) => {
            s.rows.retain(|r| r.id != id);
            if mine {
                s.renaming = None;
            }
            refused(s, body, out);
        }
        (200, _) => refused(s, "", out),
        _ => refused(s, body, out),
    }
}

fn deleted(s: &mut FilesState, id: &str) {
    s.rows.retain(|r| r.id != id);
    s.refusal = None;
}

fn delete_refused(s: &mut FilesState, id: &str, status: u16, body: &str, out: &mut Out) {
    if status == 404 {
        // The file is not there any more: what the person wanted is done.
        return deleted(s, id);
    }
    if let Some(row) = row(s, id) {
        row.busy = false;
    }
    refused(s, body, out);
}
