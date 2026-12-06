//! Time: the shell's clock arrives as a payload (`AccessOp::Tick`, and `now_ms` of the approvals answer) and nothing here
//! reads one. An approval goes at its time; an open screen is read again every [`POLL_MS`] while a person is signed in, and
//! the timer is set again when the clock steps back by more than that.

use crate::approvals::live;
use crate::out::{Out, fetch_open, signed_in};
use meldframe_app_model::AccessState;

/// How often an open screen is read again.
pub const POLL_MS: u64 = 5_000;

/// The clock moved to `now_ms`: expired approvals leave the screen, and the next read of an open screen is due or armed.
pub(crate) fn tick(s: &mut AccessState, now_ms: u64, out: &mut Out) {
    s.clock.now_ms = now_ms;
    s.approvals.rows.retain(|r| live(r, now_ms));
    if !signed_in(s) || !(s.agents.open || s.approvals.open) {
        s.clock.poll_at_ms = None;
        return;
    }
    match s.clock.poll_at_ms {
        // The first look after a screen opened: it was read when it opened, so the next read is one period away.
        None => s.clock.poll_at_ms = Some(now_ms.saturating_add(POLL_MS)),
        Some(at) if now_ms >= at => {
            s.clock.poll_at_ms = Some(now_ms.saturating_add(POLL_MS));
            fetch_open(s, out);
        }
        // A clock that stepped back would keep the screen from being read for as long as it stepped.
        Some(at) if at > now_ms.saturating_add(POLL_MS) => {
            s.clock.poll_at_ms = Some(now_ms.saturating_add(POLL_MS));
        }
        Some(_) => {}
    }
}
