//! The rules of the file list page of the app layer (ADR-0029, slice 2): the workspace's files as rows, create, rename in place, the
//! question before a delete, and the open file's being gone. `meldframe-app` holds the state (`AppState::files`, data of
//! `meldframe-app-model`) and calls [`apply`] for each `Action::Files`; this crate decides, and holds no state of its own, no clock and
//! no I/O, so it runs under WASM and in a second front end as it is.
//!
//! What it decides, in one place each:
//!
//! - the list (`step`, `answer`): the first page, a further page at the cursor the server gave (taken only when the page waits for
//!   exactly that one, so a refresh that began meanwhile is not mixed with it), the rows in the server's order with no duplicate, at
//!   most [`MAX_ROWS`], and a `401` that drops the list;
//! - create, rename and delete (`step`): a title is trimmed, empty means none, and one the server would refuse (a control or hidden
//!   character, over 128 characters or 512 bytes) is refused here and never cleaned; a row takes one request at a time; **a delete is
//!   sent only by `ConfirmDelete`, after `AskDelete` named the file**, and it is final;
//! - which file is open (`SetCurrent`): opening it again goes back to the editor, opening another is `FilesRequest::Open`, for the shell;
//! - a file that is gone (`gone`, `Deleted`, `Replaced`): the page is shown, with the reason, and the list is read again;
//! - the reading of every answer (`read`): the status and the text as the network gave them, with every text made safe and capped where
//!   it enters (rule U9), a body that is not the server's a failed read with the code `unavailable`.
//!
//! The request side (paths and bodies) stays in the shell: `FilesRequest` says what to ask for and the shell hands the answer back as
//! `Wire::Files`. The words of a refusal code are the front end's.

mod answer;
mod out;
mod read;
mod step;

pub use answer::MAX_ROWS;

use meldframe_app_model::{Effect, Event, FileGone, FilesOp, FilesState};
use out::Out;

/// Apply one step: the effects are for the shell, and the events are added to `events` for the front end (`Event::FilesChanged` when
/// what a front end reads changed).
pub fn apply(state: &mut FilesState, op: FilesOp, events: &mut Vec<Event>) -> Vec<Effect> {
    let before = state.clone();
    let mut out = Out::default();
    match op {
        FilesOp::Show {} => step::show(state, &mut out),
        FilesOp::Hide {} => step::hide(state, &mut out),
        FilesOp::Refresh {} => out::fetch_first(state, &mut out),
        FilesOp::LoadMore {} => step::load_more(state, &mut out),
        FilesOp::Create { title } => step::create(state, title, &mut out),
        FilesOp::StartRename { id } => step::start_rename(state, &id, &mut out),
        FilesOp::CancelRename {} => state.renaming = None,
        FilesOp::Rename { id, title } => step::rename(state, &id, title, &mut out),
        FilesOp::AskDelete { id } => step::ask_delete(state, &id, &mut out),
        FilesOp::ConfirmDelete {} => step::confirm_delete(state, &mut out),
        FilesOp::CancelDelete {} => state.asking = None,
        FilesOp::Open { id } => step::open(state, &id, &mut out),
        FilesOp::Dismiss {} => state.refusal = None,
        FilesOp::SetCurrent { id } => step::set_current(state, id),
        FilesOp::Deleted {} => step::gone(state, FileGone::Deleted, &mut out),
        FilesOp::Replaced {} => step::gone(state, FileGone::Replaced, &mut out),
        FilesOp::Answered { answer } => answer::take(state, answer, &mut out),
    }
    // A refusal the app layer itself made (a title it would not send, a row that is busy) is said on the page like the server's.
    if let Some(code) = out.events.iter().rev().find_map(|e| match e {
        Event::Refused { code } => Some(code.clone()),
        _ => None,
    }) {
        state.refusal = Some(code);
    }
    if before != *state {
        out.events.push(Event::FilesChanged {});
    }
    events.extend(out.events);
    out.fx
}
