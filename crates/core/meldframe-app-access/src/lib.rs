//! The rules of the access screens of the app layer (ADR-0022, slice 18): who is signed in, the agents a person lets in and
//! the approvals that wait for the person. `meldframe-app` holds the state (`AppState::access`, data of
//! `meldframe-app-model`) and calls [`apply`] for each `Action::Access`; this crate decides, and holds no state of its own,
//! no clock and no I/O, so it runs under WASM and in a second front end as it is.
//!
//! What it decides, in one place each:
//!
//! - which approvals show (`approvals`): the ones that are pending and not past their time, oldest first, at most 100, and
//!   that an approval goes from the screen at its time (`clock`), 15 minutes after it was asked, whether the server has said so
//!   or not; the answers a person may give are Approve once and Deny, and there is no third (`ApprovalDecision`);
//! - the Connected agents screen (`grants`, `words`, `step`): the rows in order (pending, active, ended), the three tier
//!   lines of a row with the cap in view, Read always in the cap and Read only until the person picks more, the buttons a row has
//!   (Approve and Deny, Revoke, Allow again, and Retry when the revoke at the identity provider gave up) and none while a
//!   decision is out;
//! - the session (`session`): signed in, signed out (a `401` anywhere ends what the screens held) or unavailable;
//! - the reading of every answer (`answer`): the status and the text as the network gave them, with every text made safe
//!   and capped where it enters (rule U9), a body that is not the server's a failed read with the code `unavailable`.
//!
//! The request side (paths and bodies) stays in the shell: `AccessRequest` says what to ask for and the shell hands
//! the answer back as `Wire::Access`.

mod answer;
mod approvals;
mod clock;
mod code;
mod grants;
mod ids;
mod json;
mod order;
mod out;
mod session;
mod step;
mod words;

pub use approvals::MAX_ROWS as MAX_APPROVALS;
pub use clock::POLL_MS;
pub use code::{error_code, is_code};
pub use grants::MAX_ROWS as MAX_GRANTS;
pub use ids::{is_approval_id, is_grant_id, is_person_id, is_workspace_id};

use meldframe_app_model::{AccessOp, AccessRequest, AccessState, Effect, Event};
use out::Out;

/// Apply one step: the effects are for the shell, and the events are added to `events` for the front end
/// (`Event::AccessChanged` when what a front end reads changed; the timers are not that).
pub fn apply(state: &mut AccessState, op: AccessOp, events: &mut Vec<Event>) -> Vec<Effect> {
    let before = (
        state.session.clone(),
        state.agents.clone(),
        state.approvals.clone(),
    );
    let mut out = Out::default();
    match op {
        AccessOp::CheckSession {} => out.ask(AccessRequest::FetchSession {}),
        AccessOp::SignIn {} => out.ask(AccessRequest::SignIn {}),
        AccessOp::SignOut { all } if out::signed_in(state) => {
            out.ask(AccessRequest::SignOut { all })
        }
        AccessOp::SignOut { .. } => out.refuse("not_signed_in"),
        AccessOp::Show { screen } => step::show(state, screen, &mut out),
        AccessOp::Hide { screen } => step::hide(state, screen),
        AccessOp::Retry {} if out::signed_in(state) => out::fetch_open(state, &mut out),
        AccessOp::Retry {} => out.refuse("not_signed_in"),
        AccessOp::PickTier { id, tier, on } => step::pick(state, &id, tier, on, &mut out),
        AccessOp::Grant { id, action } => step::grant(state, &id, action, &mut out),
        AccessOp::Decide { id, decision } => step::decide(state, &id, decision, &mut out),
        AccessOp::ApprovalRequired {} if out::signed_in(state) => {
            out::fetch_approvals(state, &mut out)
        }
        AccessOp::ApprovalRequired {} => {}
        AccessOp::Tick { now_ms } => clock::tick(state, now_ms, &mut out),
        AccessOp::Answered { answer } => answer::take(state, answer, &mut out),
    }
    let after = (&state.session, &state.agents, &state.approvals);
    if (&before.0, &before.1, &before.2) != after {
        out.events.push(Event::AccessChanged {});
    }
    events.extend(out.events);
    out.fx
}
