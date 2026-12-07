//! The three tier lines of a grant, in the proposed wording of ADR-0022 (the owner's to approve). The server holds no
//! wording (standard U5); the app layer holds it so every front end says the same thing.

use meldframe_app_model::{Tier, TierLine};

/// The tiers in their order, each with its word on the wire.
const TIERS: [(Tier, &str); 3] = [
    (Tier::Read, "read"),
    (Tier::Change, "change"),
    (Tier::Delete, "delete"),
];

/// The tiers that `has` says yes to (it is given the tier and its word), in the order of the tiers. A plain function and
/// not a generic one, so the three places that pick tiers share one copy in the page.
pub(crate) fn tiers(has: &dyn Fn(Tier, &str) -> bool) -> Vec<Tier> {
    let mut picked = Vec::new();
    for (tier, word) in TIERS {
        if has(tier, word) {
            picked.push(tier);
        }
    }
    picked
}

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
