//! The server messages of the live socket: how a stream frame becomes a [`ServerMsg`], and the error messages.

use super::hub::Out;
use axum::extract::ws::Message;
use meldframe_protocol::ServerMsg;
use meldframe_stream::Frame;

pub(super) fn text(msg: &ServerMsg) -> Message {
    Message::text(serde_json::to_string(msg).unwrap_or_default())
}

pub(super) fn wire(room: &str, f: Out) -> ServerMsg {
    match f {
        Frame::Durable { seq, data } => ServerMsg::Event {
            room: room.to_owned(),
            seq,
            actor: data.actor,
            key: Some(data.key),
            command: data.command,
        },
        Frame::Ephemeral(m) => m,
        Frame::Resync {
            after_seq,
            latest_seq,
        } => ServerMsg::Resync {
            room: room.to_owned(),
            after_seq,
            latest_seq,
        },
        Frame::Heartbeat => ServerMsg::Heartbeat {},
    }
}

pub(super) fn error(id: Option<String>, code: &str, message: &str, retryable: bool) -> ServerMsg {
    ServerMsg::Error {
        id,
        message: message.to_owned(),
        retryable,
        code: Some(code.to_owned()),
        retry_after_ms: None,
    }
}

/// A retryable error that says how long to wait.
pub(super) fn retry_error(
    id: Option<String>,
    code: &str,
    message: &str,
    wait: std::time::Duration,
) -> ServerMsg {
    let ms = u64::try_from(wait.as_millis()).unwrap_or(u64::MAX).max(1);
    ServerMsg::Error {
        id,
        message: message.to_owned(),
        retryable: true,
        code: Some(code.to_owned()),
        retry_after_ms: Some(ms),
    }
}
