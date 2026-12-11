//! The requests behind `Effect::Access` (ADR-0022, slice 18; the Connected agents, Approvals and sign-out screens): the method, path
//! and body of each of the server's person routes, written once for the shell. Like the other routes of [`crate::routes`], the
//! answer is not read here: its status and text go back as `Wire::Access` for the app layer to read (a `401` is the app layer's to
//! take as signed out), and a request that got no answer at all is an answer with status `0` and no text, which the app layer reads as
//! a failed request (`unavailable`). Every body is JSON, so a shell that sends the `content-type` of its writes is right for all.
//!
//! The sign-in is not a request: the browser leaves for the provider (`GET /v1/auth/login`), so [`access_call`] has no call for
//! `AccessRequest::SignIn` and the shell navigates.

use crate::paths::segment;
use crate::request::Method;
use crate::routes::Call;
use meldframe_app_model::{AccessAnswer, AccessRequest, Action, GrantAction, Wire};
use serde_json::json;

/// The route that starts a sign-in (`GET`, the shell adds `return_to`).
pub const LOGIN_PATH: &str = "/v1/auth/login";

/// The address the browser leaves for to sign in: the login route with the page it comes back to (`return_to`, a path and a query of
/// the page's own origin, which the server holds to a relative path and answers the root for anything else).
pub fn login_path(return_to: &str) -> String {
    format!("{LOGIN_PATH}?return_to={}", segment(return_to))
}

fn wire(answer: AccessAnswer) -> Action {
    Action::Wire {
        wire: Wire::Access { answer },
    }
}

/// What a request that got no answer says: status `0`, no text. The app layer holds the words.
fn nothing(of: impl FnOnce(u16, String) -> AccessAnswer) -> Action {
    wire(of(0, String::new()))
}

fn call(
    method: Method,
    path: String,
    body: Option<String>,
    answer: impl FnOnce(u16, String) -> AccessAnswer + Send + 'static,
    failure: Action,
) -> Call {
    Call {
        method,
        path,
        body,
        answer: Box::new(move |status, text| wire(answer(status, text))),
        failure,
    }
}

/// The request an access effect stands for, or `None` for the sign-in, which is a navigation. `now_ms` is the shell's clock when the
/// request is made: the app layer uses it to schedule access reads and to check approval expiry.
pub fn access_call(request: &AccessRequest, now_ms: u64) -> Option<Call> {
    Some(match request {
        AccessRequest::SignIn {} => return None,
        AccessRequest::FetchSession {} => call(
            Method::Get,
            "/v1/session".into(),
            None,
            move |status, body| AccessAnswer::Session {
                status,
                body,
                now_ms,
            },
            nothing(move |status, body| AccessAnswer::Session {
                status,
                body,
                now_ms,
            }),
        ),
        AccessRequest::SignOut { all } => call(
            Method::Post,
            "/v1/session/logout".into(),
            // An empty body ends this sign-in; `{"all": true}` ends every one of the person.
            all.then(|| json!({ "all": true }).to_string()),
            |status, body| AccessAnswer::SignOut { status, body },
            nothing(|status, body| AccessAnswer::SignOut { status, body }),
        ),
        AccessRequest::FetchGrants {} => call(
            Method::Get,
            "/v1/grants".into(),
            None,
            |status, body| AccessAnswer::Grants { status, body },
            nothing(|status, body| AccessAnswer::Grants { status, body }),
        ),
        AccessRequest::Grant { id, action, cap } => {
            let base = format!("/v1/grants/{}", segment(id));
            let (method, path, with_cap) = match action {
                GrantAction::Approve => (Method::Post, format!("{base}/approve"), true),
                GrantAction::AllowAgain => (Method::Post, format!("{base}/allow-again"), true),
                GrantAction::Deny => (Method::Post, format!("{base}/deny"), false),
                GrantAction::Revoke => (Method::Delete, base, false),
                GrantAction::RetryRevoke => (Method::Post, format!("{base}/retry-revoke"), false),
            };
            let body = with_cap
                .then(|| cap.as_ref().map(|c| json!({ "cap": c }).to_string()))
                .flatten();
            let (a, b) = (id.clone(), id.clone());
            let action = *action;
            call(
                method,
                path,
                body,
                move |status, body| AccessAnswer::Grant {
                    id: a,
                    action,
                    status,
                    body,
                },
                nothing(move |status, body| AccessAnswer::Grant {
                    id: b,
                    action,
                    status,
                    body,
                }),
            )
        }
        AccessRequest::FetchApprovals {} => call(
            Method::Get,
            "/v1/approvals".into(),
            None,
            move |status, body| AccessAnswer::Approvals {
                now_ms,
                status,
                body,
            },
            nothing(move |status, body| AccessAnswer::Approvals {
                now_ms,
                status,
                body,
            }),
        ),
        AccessRequest::Decide { id, decision } => {
            let (a, b, decision) = (id.clone(), id.clone(), *decision);
            call(
                Method::Post,
                format!("/v1/approvals/{}/decision", segment(id)),
                Some(json!({ "decision": decision }).to_string()),
                move |status, body| AccessAnswer::Approval {
                    id: a,
                    decision,
                    status,
                    body,
                },
                nothing(move |status, body| AccessAnswer::Approval {
                    id: b,
                    decision,
                    status,
                    body,
                }),
            )
        }
    })
}

#[cfg(test)]
mod tests;
