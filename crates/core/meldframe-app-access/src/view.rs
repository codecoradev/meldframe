//! What a front end asks of the access state to draw it, decided once here so no view holds a rule (U2): whether the signed-in person is a
//! person and not an agent's credential (the bar is for a person only), how many approvals and agents wait for an answer (the numbers on
//! the bar), whether a tier line can be switched (not Read, and not while a decision of its row is out) and whether either screen is
//! open (it is a dialog: the keys and the palette are the app layer's, and a shell's own message is not said twice).

use meldframe_app_model::{AccessState, GrantRow, GrantStatus, SessionState, TierLine};
use meldframe_text::PERSON_PREFIX;

/// Whether the session is a person's: signed in, with an actor that starts with `person:`. An agent's credential (a development token
/// is one), a signed-out page and a server that could not say have nobody to decide.
pub fn is_person(session: &SessionState) -> bool {
    matches!(session, SessionState::SignedIn { actor, .. } if actor.starts_with(PERSON_PREFIX))
}

/// How many approvals wait for the person: the rows the Approvals screen shows (pending and not past their time).
pub fn approvals_waiting(s: &AccessState) -> usize {
    s.approvals.rows.len()
}

/// How many agents wait for an answer: the pending rows of the Connected agents screen.
pub fn agents_asking(s: &AccessState) -> usize {
    s.agents
        .rows
        .iter()
        .filter(|r| r.status == GrantStatus::Pending)
        .count()
}

/// Whether a tier line of `row` can be switched: it is not locked (Read is always in, and a grant that is not being chosen has every line
/// locked) and no decision of the row is out.
pub fn can_switch(row: &GrantRow, line: &TierLine) -> bool {
    !line.locked && !row.busy
}

/// Whether either access screen is open.
pub fn screen_open(s: &AccessState) -> bool {
    s.agents.open || s.approvals.open
}
