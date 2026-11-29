//! The refusal of the client itself (E8.1.8, rule U5): the server does not accept this kind of client, or this build is too
//! old for it. Both come as `{"error": {"code", "message", "retryable"}}` with status 403, to an op, to the load of the file
//! and to the handshake of the live socket, and neither is mended by trying again.

use meldframe_app_model::Frame;
use meldframe_text::{MAX_LABEL, label};
use serde_json::Value;

/// The codes of the two refusals (`docs/error-codes.md`).
const CODES: [&str; 2] = ["client_kind_refused", "client_too_old"];

/// The frame an answer stands for when it is one of the two refusals, else `None`. Only status 403 with one of the two
/// codes counts: a proxy or a gateway that writes the same words under another status is not the server. The message is
/// the server's text and comes from the network, so it is made safe to show and cut once here (rule U9) and kept only when
/// it is text; one that is missing, not text or nothing once made safe is empty, and the front end words the code.
pub(super) fn client_refused(status: u16, body: &str) -> Option<Frame> {
    if status != 403 {
        return None;
    }
    let error = serde_json::from_str::<Value>(body).ok()?;
    let error = error.get("error")?;
    let code = error.get("code")?.as_str()?;
    let code = CODES.into_iter().find(|c| *c == code)?;
    let message = error
        .get("message")
        .and_then(Value::as_str)
        .map(|m| label(m, MAX_LABEL))
        .unwrap_or_default();
    Some(Frame::ClientRefused {
        code: code.into(),
        message,
    })
}
