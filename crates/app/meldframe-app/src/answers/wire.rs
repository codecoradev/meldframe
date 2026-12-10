//! The dispatch of a raw answer or frame to the file that checks it, and the checks every answer shares.

use super::{assets, batches, checkpoints, ops, raster, refusal, subscribe};
use meldframe_app_model::{AccessOp, Action, FilesOp, Frame, Wire};

pub(crate) use meldframe_app_access::{error_code, is_code};
use serde_json::Value;

/// What a raw answer or frame stands for: the action to carry on with, or `None` for a frame that does not pass.
pub fn action_of(wire: Wire) -> Option<Action> {
    Some(match wire {
        Wire::Access { answer } => Action::Access {
            op: AccessOp::Answered { answer },
        },
        Wire::Files { answer } => Action::Files {
            op: FilesOp::Answered { answer },
        },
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
