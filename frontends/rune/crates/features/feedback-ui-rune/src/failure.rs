//! What the window says when the file did not open or the editor could not start. There is no app layer behind this page (it stands in
//! the place of the editor), so what the server or the platform said is made safe and cut here, once (rule U9, [`crate::safe`]).
//!
//! The words are the web copy's (`packages/web-feedback/src/failure.ts`). Not reachable today, so not drawn, as there: "File not found"
//! (the server opens an unknown file as an empty one), "Session expired" (there is no sign-in yet) and "Workspace is read-only" (no
//! state for it). The storage limit is a toast (`quota_storage`). Where it differs: the hint about a WASM bridge that is not built is
//! the web build's, so it is left out, and the hint for a missing development token names the app and not the web page.

use crate::safe::safe;

/// How the start failed.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Failure {
    /// The request for the file got no answer (`status` 0) or was refused or failed (`body` is what the server said).
    Load { status: u16, body: String },
    /// Anything else: the editor failed to start; `message` is what the platform said.
    Start { message: String },
}

/// What kind of failure the page is about.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FailureKind {
    NoAccess,
    NotAccepted,
    Unreachable,
    Server,
    Start,
}

/// What the page says.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ErrorPage {
    pub kind: FailureKind,
    pub title: &'static str,
    pub text: &'static str,
    /// What the server or the platform said, for the person who has to fix it.
    pub detail: Option<String>,
    /// The label of the one button: it loads the file again.
    pub action: &'static str,
}

/// The key of the title of the page, for a host that moves the focus there (`Tx::focus`); Rune's `autofocus` is for modals.
pub const ERROR_TITLE_KEY: &str = crate::keys::ERROR_TITLE;

const AGAIN: &str = "Try again";
const BODY_MAX: usize = 200;
const MESSAGE_MAX: usize = 500;

/// What only a developer running `just dev` needs to read.
const DEV_HINT: &str =
    "The dev credential is missing or wrong: run `just dev` first, then open the app again.";

/// The page for a failure. Only a refusal or a missing answer of the request for the file says something about the server; any other
/// failure is the editor failing to start and shows its own message. `dev` is true in a development build, which adds the hint for a
/// missing token to the 401 page.
pub fn page_for(failure: &Failure, dev: bool) -> ErrorPage {
    match failure {
        Failure::Load { status, body } => load_page(*status, body, dev),
        Failure::Start { message } => {
            let detail = safe(message, MESSAGE_MAX);
            ErrorPage {
                kind: FailureKind::Start,
                title: "The editor could not start",
                text: "Nothing was changed.",
                detail: (!detail.is_empty()).then_some(detail),
                action: AGAIN,
            }
        }
    }
}

fn load_page(status: u16, body: &str, dev: bool) -> ErrorPage {
    let body = safe(body, BODY_MAX);
    let said = if body.is_empty() {
        format!("The server answered {status}.")
    } else {
        format!("The server answered {status}: {body}")
    };
    let page = |kind, title, text, detail| ErrorPage {
        kind,
        title,
        text,
        detail,
        action: AGAIN,
    };
    match status {
        403 => page(
            FailureKind::NoAccess,
            "No access to this file",
            "The server would not open this file for this window. Nothing was changed. Ask the owner to share it.",
            Some(said),
        ),
        401 => page(
            FailureKind::NotAccepted,
            "The server did not accept this app",
            "The login this app sent was refused, so the file did not open. Nothing was changed.",
            Some(if dev {
                format!("{said} {DEV_HINT}")
            } else {
                said
            }),
        ),
        0 => page(
            FailureKind::Unreachable,
            "Can't reach the server",
            "This app could not open the file, so nothing was changed. Check the connection and try again.",
            None,
        ),
        _ => page(
            FailureKind::Server,
            "The server could not open the file",
            "Nothing was changed. Try again in a moment.",
            Some(said),
        ),
    }
}
