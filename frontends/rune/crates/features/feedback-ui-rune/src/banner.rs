//! The banners over the canvas and their words: the canvas could not start, and the connection while it is not live.
//!
//! The state is the app layer's (`AppState::connection`, `pending`, `client_refusal`); this only words it. Pure, and no rule of the
//! product: whether the connection is down, how many changes wait and why the server turned the client away are the app layer's.
//! The words are the web copy's (`packages/web-feedback/src/connection.ts`), with `window` where the web says page or tab, because
//! this front end is a native window as well as a browser page; the refusal of the client is new (the web copy has none).

use crate::out::Out;
use crate::safe::safe;
use meldframe_app_model::{AppState, ClientRefusal, Connection};

/// The tone of a banner or of a toast: a warning waits to be read, a danger interrupts.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Tone {
    Warning,
    Danger,
}

/// What a banner's one button does; the host decides how (see [`Out`]).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BannerAction {
    Retry,
    Reload,
}

impl BannerAction {
    pub fn label(self) -> &'static str {
        match self {
            BannerAction::Retry => "Retry now",
            BannerAction::Reload => "Reload",
        }
    }

    pub fn out(self) -> Out {
        match self {
            BannerAction::Retry => Out::Retry,
            BannerAction::Reload => Out::Reload,
        }
    }
}

/// A banner over the canvas. The `id` says what it is about, so a banner that stays is one element while its words change.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Banner {
    pub id: &'static str,
    pub tone: Tone,
    pub text: String,
    pub action: Option<BannerAction>,
}

/// The longest the browser's or the platform's reason for a canvas that could not start is kept, in characters.
const CANVAS_DETAIL_MAX: usize = 500;

fn changes(n: usize) -> String {
    format!("{n} {}", if n == 1 { "change" } else { "changes" })
}

/// The words of a refusal of the client itself. The server's own message (made safe by the app layer) follows, when it sent one.
fn refusal_text(r: &ClientRefusal) -> String {
    let words = match r.code.as_str() {
        "client_kind_refused" => "The server does not accept this kind of client.",
        "client_too_old" => "This app is older than the server accepts. Update it.",
        _ => "The server turned this client away.",
    };
    if r.message.is_empty() {
        format!("{words} Edits are not sent.")
    } else {
        format!("{words} Edits are not sent. The server said: {}", r.message)
    }
}

/// The banner for a connection that is not live, or none while it is connecting or live. A halted connection says why when the server
/// turned the client away (nothing mends that by trying again, so no button) and otherwise that the window and the server no longer
/// agree about the file (Reload).
pub fn connection_banner(state: &AppState) -> Option<Banner> {
    let pending = state.pending.len();
    match state.connection {
        Connection::Reconnecting { attempt } => Some(Banner {
            id: "connection",
            tone: Tone::Warning,
            text: if pending > 0 {
                format!(
                    "Reconnecting to the server. {} will be sent when it is back; keep this window open. Attempt {attempt}.",
                    changes(pending)
                )
            } else {
                format!("Reconnecting to the server. Attempt {attempt}.")
            },
            action: None,
        }),
        Connection::Offline => Some(Banner {
            id: "connection",
            tone: Tone::Warning,
            text: if pending > 0 {
                let be = if pending == 1 { "is" } else { "are" };
                format!(
                    "Offline. Can't reach the server. {} {be} waiting to be sent; keep this window open.",
                    changes(pending)
                )
            } else {
                "Offline. Can't reach the server.".to_owned()
            },
            action: Some(BannerAction::Retry),
        }),
        Connection::Halted => Some(match &state.client_refusal {
            Some(r) => Banner {
                id: "refused",
                tone: Tone::Danger,
                text: refusal_text(r),
                action: None,
            },
            None => Banner {
                id: "halted",
                tone: Tone::Danger,
                text: "This window and the server no longer agree about the file.".to_owned(),
                action: Some(BannerAction::Reload),
            },
        }),
        Connection::Connecting | Connection::Live => None,
    }
}

/// The banner for a canvas that could not start. `detail` is the reason the platform gave, text from outside that never enters the app
/// layer, so it is made safe and cut here (rule U9); an empty one says nothing more.
pub fn canvas_banner(detail: &str) -> Banner {
    let detail = safe(detail, CANVAS_DETAIL_MAX);
    Banner {
        id: "canvas-error",
        tone: Tone::Danger,
        text: if detail.is_empty() {
            "The canvas could not start.".to_owned()
        } else {
            format!("The canvas could not start: {detail}")
        },
        action: None,
    }
}

/// The banners in the order the web copy puts them: the canvas first, then the connection.
pub fn banners(state: &AppState, canvas_error: Option<&str>) -> Vec<Banner> {
    canvas_error
        .map(canvas_banner)
        .into_iter()
        .chain(connection_banner(state))
        .collect()
}
