//! The dispatch of a raw answer or frame to the file that checks it, and the checks every answer shares.

use super::{assets, batches, checkpoints, ops, raster, refusal, subscribe};
use meldframe_app_model::{Action, Frame, Wire};
use serde_json::Value;

/// The code of an error answer: a short snake_case word, else `unavailable`. The body may come from a proxy, so it is
/// read as JSON and nothing else of it is kept.
pub(crate) fn error_code(body: &str) -> String {
    let code = serde_json::from_str::<Value>(body)
        .ok()
        .and_then(|v| v.get("error")?.get("code")?.as_str().map(String::from));
    match code {
        Some(c) if is_code(&c) => c,
        _ => "unavailable".into(),
    }
}

pub(crate) fn is_code(c: &str) -> bool {
    c.len() <= 64
        && c.starts_with(|f: char| f.is_ascii_lowercase())
        && c.bytes()
            .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'_')
}

/// What a raw answer or frame stands for: the action to carry on with, or `None` for a frame that does not pass.
pub fn action_of(wire: Wire) -> Option<Action> {
    Some(match wire {
        Wire::Batches { status, body } => batches::list(status, &body),
        Wire::BatchReview { status, body } => batches::review(status, &body),
        Wire::Checkpoints { status, body } => checkpoints::list(status, &body),
        Wire::CheckpointPosted { key, status, body } => checkpoints::posted(key, status, &body),
        Wire::CheckpointState { n, status, body } => checkpoints::state(n, status, &body),
        Wire::Assets {
            request,
            after,
            status,
            body,
        } => assets::page(request, after, status, &body),
        Wire::Capture { now_ms, text } => raster::capture(now_ms, text.expose())?,
        Wire::Drawn {
            request,
            status,
            body,
        } => raster::drawn(request, status, &body),
        Wire::Delivered {
            request,
            status,
            body,
        } => raster::delivered(request, status, &body),
        Wire::Hint { now_ms, text } => {
            let frame = hint(&text)?;
            Action::Frame { now_ms, frame }
        }
        Wire::OpRefused {
            now_ms,
            key,
            status,
            body,
        } => ops::refused(now_ms, key, status, &body)?,
        Wire::ConnectRefused {
            now_ms,
            status,
            body,
        } => Action::Frame {
            now_ms,
            frame: refusal::client_refused(status, &body)?,
        },
        Wire::SubscribeRefused { now_ms, text } => {
            let frame = subscribe::refused(&text)?;
            Action::Frame { now_ms, frame }
        }
    })
}

/// A `batch`, `touch` or `checkpoint` frame of the socket as the app's frame; `None` for any other text and for one that
/// does not pass.
fn hint(text: &str) -> Option<Frame> {
    let Value::Object(map) = serde_json::from_str(text).ok()? else {
        return None;
    };
    match map.get("type")?.as_str()? {
        "batch" => batches::frame(map),
        "touch" => batches::touch(map),
        "checkpoint" => checkpoints::frame(map),
        _ => None,
    }
}
