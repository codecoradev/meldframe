//! Time: the shell's clock arrives as a payload (`AccessOp::Tick`, and `now_ms` of the approvals answer) and nothing here
//! reads one. An approval goes at its time; what a person signed in has is read again on two periods: a screen that is
//! open every [`POLL_MS`], and with no screen open the lists are still read every [`BACKGROUND_POLL_MS`], so the waiting
//! counts a badge shows stay alive without a screen. The timer is set again when the clock steps back by more than the
//! period in force.

use crate::approvals::live;
use crate::out::{Out, fetch_approvals, fetch_grants, fetch_open, signed_in};
use meldframe_app_model::AccessState;

/// How often an open screen is read again.
pub const POLL_MS: u64 = 5_000;

/// How often the lists are read again while a person is signed in and no screen is open, so the waiting counts stay alive.
pub const BACKGROUND_POLL_MS: u64 = 30_000;

/// The period in force: an open screen is read often, the lists in the background are read slowly.
pub(crate) fn period(s: &AccessState) -> u64 {
    if s.agents.open || s.approvals.open {
        POLL_MS
    } else {
        BACKGROUND_POLL_MS
    }
}

/// The clock moved to `now_ms`: expired approvals leave, and the next read is due or armed. A person who is signed in is
/// read on the period in force, open screen or not.
pub(crate) fn tick(s: &mut AccessState, now_ms: u64, out: &mut Out) {
    s.clock.now_ms = now_ms;
    s.approvals.rows.retain(|r| live(r, now_ms));
    if !signed_in(s) {
        s.clock.poll_at_ms = None;
        return;
    }
    let period = period(s);
    match s.clock.poll_at_ms {
        None => s.clock.poll_at_ms = Some(now_ms.saturating_add(period)),
        Some(at) if now_ms >= at => {
            s.clock.poll_at_ms = Some(now_ms.saturating_add(period));
            if s.agents.open || s.approvals.open {
                fetch_open(s, out);
            } else {
                fetch_grants(s, out);
                fetch_approvals(s, out);
            }
        }
        // A clock that stepped back would keep the lists from being read for as long as it stepped.
        Some(at) if at > now_ms.saturating_add(period) => {
            s.clock.poll_at_ms = Some(now_ms.saturating_add(period));
        }
        Some(_) => {}
    }
}
