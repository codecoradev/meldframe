//! What a person does: the steps of `AccessOp` other than the shell's answers and its clock. Each one checks the gate
//! (`not_signed_in`), then the id (`invalid_id`), then the row (`not_found`, `busy`, `not_allowed`), and refuses with
//! nothing changed; a step that is carried out makes one request and marks the row busy until its answer comes.

use crate::grants::{buttons, choosable, settle};
use crate::ids::{is_approval_id, is_grant_id};
use crate::out::{Out, fetch_approvals, fetch_grants, signed_in};
use crate::words::tiers;
use meldframe_app_model::{
    AccessRequest, AccessScreen, AccessState, ApprovalDecision, GrantAction, Tier,
};

/// Open a screen and read what it shows.
pub(crate) fn show(s: &mut AccessState, screen: AccessScreen, out: &mut Out) {
    if !signed_in(s) {
        return out.refuse("not_signed_in");
    }
    match screen {
        AccessScreen::Agents => {
            s.agents.open = true;
            fetch_grants(s, out);
        }
        AccessScreen::Approvals => {
            s.approvals.open = true;
            fetch_approvals(s, out);
        }
    }
}

/// Close a screen; with none open the timer stops.
pub(crate) fn hide(s: &mut AccessState, screen: AccessScreen) {
    match screen {
        AccessScreen::Agents => s.agents.open = false,
        AccessScreen::Approvals => s.approvals.open = false,
    }
    if !s.agents.open && !s.approvals.open {
        s.clock.poll_at_ms = None;
    }
}

/// Switch a tier of the cap picked for a pending or ended grant. Read is always in the cap.
pub(crate) fn pick(s: &mut AccessState, id: &str, tier: Tier, on: bool, out: &mut Out) {
    if !signed_in(s) {
        return out.refuse("not_signed_in");
    }
    let Some(row) = s.agents.rows.iter_mut().find(|r| r.id == id) else {
        return out.refuse("not_found");
    };
    if row.busy {
        return out.refuse("busy");
    }
    if !choosable(row.status) {
        return out.refuse("not_allowed");
    }
    if tier == Tier::Read && !on {
        return out.refuse("invalid");
    }
    // The tiers picked, in the order of the tiers, with this one on or off.
    let picked = tiers(&|t, _| {
        if t == tier {
            on
        } else {
            row.chosen.contains(&t)
        }
    });
    row.chosen = picked;
    settle(row);
}

/// Press a button of a grant: one request, and the row waits for its answer.
pub(crate) fn grant(s: &mut AccessState, id: &str, action: GrantAction, out: &mut Out) {
    if !signed_in(s) {
        return out.refuse("not_signed_in");
    }
    if !is_grant_id(id) {
        return out.refuse("invalid_id");
    }
    let Some(row) = s.agents.rows.iter_mut().find(|r| r.id == id) else {
        return out.refuse("not_found");
    };
    if row.busy {
        return out.refuse("busy");
    }
    if !buttons(row.status, row.revoke, false).contains(&action) {
        return out.refuse("not_allowed");
    }
    let cap = matches!(action, GrantAction::Approve | GrantAction::AllowAgain)
        .then(|| row.chosen.clone());
    row.busy = true;
    settle(row);
    out.ask(AccessRequest::Grant {
        id: id.into(),
        action,
        cap,
    });
}

/// Answer an approval: Approve once or Deny, one request, and the row waits for its answer. A row past its time is gone.
pub(crate) fn decide(s: &mut AccessState, id: &str, decision: ApprovalDecision, out: &mut Out) {
    if !signed_in(s) {
        return out.refuse("not_signed_in");
    }
    if !is_approval_id(id) {
        return out.refuse("invalid_id");
    }
    let now = s.clock.now_ms;
    let Some(at) = s.approvals.rows.iter().position(|r| r.id == id) else {
        return out.refuse("not_found");
    };
    if !crate::approvals::live(&s.approvals.rows[at], now) {
        s.approvals.rows.remove(at);
        return out.refuse("expired");
    }
    let row = &mut s.approvals.rows[at];
    if row.busy {
        return out.refuse("busy");
    }
    row.busy = true;
    row.can = crate::approvals::buttons(true);
    out.ask(AccessRequest::Decide {
        id: id.into(),
        decision,
    });
}
