//! What a person does on the page: each step changes the state and may ask the shell for a request.

use crate::out::{Out, fetch_first};
use meldframe_app_model::{Event, FileGone, FileQuestion, FileRow, FilesRequest, FilesState};
use meldframe_text::{file_name, plain};

/// The longest a file title is, in bytes: the server's own rule (ADR-0029).
const MAX_TITLE_BYTES: usize = 512;
/// The longest a file title is, in characters: the server's own rule (ADR-0029).
pub(crate) const MAX_TITLE_CHARS: usize = 128;

/// The title a request carries: trimmed, `None` when nothing is left, and `Err` for text the server would refuse (it refuses and never
/// cleans, so the page does not send it).
pub(crate) fn request_title(text: Option<&str>) -> Result<Option<String>, ()> {
    let Some(text) = text.map(str::trim).filter(|t| !t.is_empty()) else {
        return Ok(None);
    };
    plain(text, MAX_TITLE_CHARS, MAX_TITLE_BYTES).map_err(|_| ())?;
    Ok(Some(text.to_owned()))
}

pub(crate) fn row<'a>(s: &'a mut FilesState, id: &str) -> Option<&'a mut FileRow> {
    s.rows.iter_mut().find(|r| r.id == id)
}

/// Show the page and read the list.
pub(crate) fn show(s: &mut FilesState, out: &mut Out) {
    s.shown = true;
    fetch_first(s, out);
}

/// Back to the editor. Refused when the file it shows is gone, or when there is none (a page that started on the list): there is
/// nothing to go back to.
pub(crate) fn hide(s: &mut FilesState, out: &mut Out) {
    if s.gone.is_some() || s.current.is_none() {
        out.events.push(Event::refused("not_allowed"));
    } else {
        s.shown = false;
    }
}

/// Read the next page.
pub(crate) fn load_more(s: &mut FilesState, out: &mut Out) {
    let Some(after) = s.cursor.clone() else {
        return;
    };
    if s.more && !s.loading && !s.loading_more {
        s.loading_more = true;
        out.ask(FilesRequest::FetchPage { after: Some(after) });
    }
}

/// Make a file.
pub(crate) fn create(s: &mut FilesState, title: Option<String>, out: &mut Out) {
    if s.creating {
        return out.events.push(Event::refused("busy"));
    }
    let Ok(title) = request_title(title.as_deref()) else {
        return out.events.push(Event::refused("invalid"));
    };
    s.creating = true;
    s.refusal = None;
    out.ask(FilesRequest::Create { title });
}

/// Edit the title of a row in place.
pub(crate) fn start_rename(s: &mut FilesState, id: &str, out: &mut Out) {
    match row(s, id) {
        None => out.events.push(Event::refused("not_found")),
        Some(r) if r.busy => out.events.push(Event::refused("busy")),
        Some(_) => {
            s.renaming = Some(id.to_owned());
            s.refusal = None;
        }
    }
}

/// Set the title of a row. The same title asks nothing; a title the server would refuse is refused here and the edit stays open.
pub(crate) fn rename(s: &mut FilesState, id: &str, title: Option<String>, out: &mut Out) {
    let Ok(title) = request_title(title.as_deref()) else {
        return out.events.push(Event::refused("invalid"));
    };
    let editing = s.renaming.as_deref() == Some(id);
    let Some(r) = row(s, id) else {
        return out.events.push(Event::refused("not_found"));
    };
    if r.busy {
        // A commit that comes twice (Return, then the field losing the focus) is one request.
        if !editing {
            out.events.push(Event::refused("busy"));
        }
        return;
    }
    if r.title == title {
        s.renaming = None;
        return;
    }
    r.busy = true;
    s.refusal = None;
    out.ask(FilesRequest::Rename {
        id: id.to_owned(),
        title,
    });
}

/// The question before a delete.
pub(crate) fn ask_delete(s: &mut FilesState, id: &str, out: &mut Out) {
    match row(s, id) {
        None => out.events.push(Event::refused("not_found")),
        Some(r) if r.busy => out.events.push(Event::refused("busy")),
        Some(r) => {
            let question = FileQuestion {
                id: r.id.clone(),
                title: r.title.clone(),
            };
            s.asking = Some(question);
            s.refusal = None;
        }
    }
}

/// The delete the question named: the only step that sends one, and it is final.
pub(crate) fn confirm_delete(s: &mut FilesState, out: &mut Out) {
    let Some(question) = s.asking.take() else {
        return out.events.push(Event::refused("not_allowed"));
    };
    match row(s, &question.id) {
        None => out.events.push(Event::refused("not_found")),
        Some(r) if r.busy => out.events.push(Event::refused("busy")),
        Some(r) => {
            r.busy = true;
            s.refusal = None;
            out.ask(FilesRequest::Delete { id: question.id });
        }
    }
}

/// Open a file. The one the editor has open goes back to the editor; any other is the shell's to open.
pub(crate) fn open(s: &mut FilesState, id: &str, out: &mut Out) {
    if file_name(id).is_err() || !s.rows.iter().any(|r| r.id == id) {
        return out.events.push(Event::refused("not_found"));
    }
    if s.current.as_deref() == Some(id) && s.gone.is_none() {
        s.shown = false;
    } else {
        out.ask(FilesRequest::Open { id: id.to_owned() });
    }
}

/// The shell says which file the editor has open.
pub(crate) fn set_current(s: &mut FilesState, id: Option<String>) {
    s.current = id.filter(|i| file_name(i).is_ok());
    let current = s.current.clone();
    for r in &mut s.rows {
        r.current = current.as_deref() == Some(r.id.as_str());
    }
}

/// The open file is gone: the page is what the person sees, the list is read again, and the page says why.
pub(crate) fn gone(s: &mut FilesState, why: FileGone, out: &mut Out) {
    s.gone = Some(why);
    s.shown = true;
    s.asking = None;
    s.renaming = None;
    fetch_first(s, out);
}
