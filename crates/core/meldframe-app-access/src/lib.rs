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
//! - what a front end asks of the state to draw it (`view`): whether the signed-in actor is a person, how many approvals and agents
//!   wait, whether a tier line can be switched and whether a screen is open, so no view holds a rule (U2).
//!
//! The cargo feature `access` (on by default) is all of this except `error_code` and `is_code`, which every answer of the
//! app layer reads. Without it the crate is those two functions: a build that draws no access screen leaves the feature off
//! and carries none of the readers (the Rune manifests do, but for `access-ui-rune`, which turns it on).
//!
//! The request side (paths and bodies) stays in the shell: `AccessRequest` says what to ask for and the shell hands
//! the answer back as `Wire::Access`.

#[cfg(feature = "access")]
mod answer;
#[cfg(feature = "access")]
mod approvals;
#[cfg(feature = "access")]
mod clock;
mod code;
#[cfg(feature = "access")]
mod grants;
#[cfg(feature = "access")]
mod ids;
#[cfg(feature = "access")]
mod json;
#[cfg(feature = "access")]
mod order;
#[cfg(feature = "access")]
mod out;
#[cfg(feature = "access")]
mod session;
#[cfg(feature = "access")]
mod step;
#[cfg(feature = "access")]
pub mod view;
#[cfg(feature = "access")]
mod words;

#[cfg(feature = "access")]
pub use approvals::MAX_ROWS as MAX_APPROVALS;
#[cfg(feature = "access")]
pub use clock::POLL_MS;
pub use code::{error_code, is_code};
#[cfg(feature = "access")]
pub use grants::MAX_ROWS as MAX_GRANTS;
#[cfg(feature = "access")]
pub use ids::{is_approval_id, is_grant_id, is_person_id, is_workspace_id};

#[cfg(feature = "access")]
use meldframe_app_model::{AccessOp, AccessRequest, AccessState, Effect, Event};
#[cfg(feature = "access")]
use out::Out;

#[cfg(feature = "access")]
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
