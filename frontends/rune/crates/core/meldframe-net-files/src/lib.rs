//! The requests behind `Effect::Files` (ADR-0029, slice 2; the file list page): the verb, path and body of each of the server's file
//! routes, written once for the shell. Like the other routes of `meldframe-net-core`, the answer is not read here: its status and text go
//! back as `Wire::Files` for the app layer to read, and a request that got no answer at all is an answer with status `0` and no text, which
//! the app layer reads as a failed request (`unavailable`). Every body is JSON, so a shell that sends the `content-type` of its writes
//! is right for all.
//!
//! `FilesRequest::Open` is not a request: the shell opens the file itself, so [`files_call`] has no call for it. The crate does not know the
//! shell's own `Method` and `Call` (`meldframe-net-core` maps these to them), so that the net core can depend on it.

use meldframe_app_model::{Action, FilesAnswer, FilesRequest, Wire};
use serde_json::{Map, Value, json};

/// How many files a page of the list asks for: the route's default, written so the page size does not depend on it.
pub const PAGE: u32 = 50;

/// The verbs of the file routes.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Verb {
    Get,
    Post,
    Patch,
    Delete,
}

/// One request and what its answer, or the lack of one, is called.
pub struct FilesCall {
    pub verb: Verb,
    pub path: String,
    pub body: Option<String>,
    /// The action for the status and the text of an answer, as the network gave them.
    pub answer: Box<dyn FnOnce(u16, String) -> Action + Send>,
    /// The action for a request that got no answer.
    pub failure: Action,
}

impl std::fmt::Debug for FilesCall {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("FilesCall")
            .field("verb", &self.verb)
            .field("path", &self.path)
            .field("body", &self.body)
            .field("failure", &self.failure)
            .finish_non_exhaustive()
    }
}

fn wire(answer: FilesAnswer) -> Action {
    Action::Wire {
        wire: Wire::Files { answer },
    }
}

fn call(
    verb: Verb,
    path: String,
    body: Option<Value>,
    answer: impl Fn(u16, String) -> FilesAnswer + Send + Clone + 'static,
) -> FilesCall {
    let late = answer.clone();
    FilesCall {
        verb,
        path,
        body: body.map(|b| b.to_string()),
        answer: Box::new(move |status, text| wire(answer(status, text))),
        failure: wire(late(0, String::new())),
    }
}

/// The request a files effect stands for, or `None` for `FilesRequest::Open`, which is the shell's own. `segment` writes one path
/// segment (the shell's percent-encoding, which a file id and a cursor go through).
pub fn files_call(request: &FilesRequest, segment: fn(&str) -> String) -> Option<FilesCall> {
    Some(match request {
        FilesRequest::Open { .. } => return None,
        FilesRequest::FetchPage { after } => {
            let query = match after {
                Some(cursor) => format!("limit={PAGE}&after={}", segment(cursor)),
                None => format!("limit={PAGE}"),
            };
            let after = after.clone();
            call(
                Verb::Get,
                format!("/v1/files?{query}"),
                None,
                move |status, body| FilesAnswer::Page {
                    after: after.clone(),
                    status,
                    body,
                },
            )
        }
        FilesRequest::Create { title } => {
            let mut body = Map::new();
            if let Some(title) = title {
                body.insert("title".into(), json!(title));
            }
            call(
                Verb::Post,
                "/v1/files".into(),
                Some(Value::Object(body)),
                |status, body| FilesAnswer::Created { status, body },
            )
        }
        FilesRequest::Rename { id, title } => {
            let id = id.clone();
            call(
                Verb::Patch,
                format!("/v1/files/{}", segment(&id)),
                Some(json!({ "title": title })),
                move |status, body| FilesAnswer::Renamed {
                    id: id.clone(),
                    status,
                    body,
                },
            )
        }
        FilesRequest::Delete { id } => {
            let id = id.clone();
            call(
                Verb::Delete,
                format!("/v1/files/{}", segment(&id)),
                None,
                move |status, body| FilesAnswer::Deleted {
                    id: id.clone(),
                    status,
                    body,
                },
            )
        }
    })
}

#[cfg(test)]
mod tests;
