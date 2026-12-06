//! The three tier lines of a grant, in the proposed wording of ADR-0022 (the owner's to approve). The server holds no
//! wording (standard U5); the app layer holds it so every front end says the same thing.

use meldframe_app_model::{Tier, TierLine};

/// What each tier lets an agent do, in the order of the tiers.
const LINES: [(Tier, &str); 3] = [
    (Tier::Read, "See your designs (Read)"),
    (
        Tier::Change,
        "Create and change designs; changes can be reverted (Change)",
    ),
    (
        Tier::Delete,
        "Delete frames and large parts of a design; you are asked first unless you change that in Meldframe (Delete)",
    ),
];

/// The three lines for the cap in view. `choosable` is true for a grant whose cap the person is picking (pending or
/// ended): its lines can be switched, except Read, which is always in. The lines of an active grant are all locked,
/// because the cap changes only by ending the grant.
pub fn lines(view: &[Tier], choosable: bool) -> Vec<TierLine> {
    LINES
        .iter()
        .map(|(tier, text)| TierLine {
            tier: *tier,
            text: (*text).into(),
            granted: view.contains(tier),
            locked: !choosable || *tier == Tier::Read,
        })
        .collect()
}
