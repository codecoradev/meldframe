//! Seeded random histories against the memory adapter: three people, four clients, ten-odd kinds of call and a clock that
//! mostly moves forward and sometimes jumps back, with the invariants of ADR-0022 checked after every call. A failure
//! prints its seed; `MELDFRAME_SEED=<n>` replays one and `MELDFRAME_SEEDS=<n>` sets how many run (300 natively, 20
//! under WASM, where the environment does not reach a test).

// Under WASM these tests run through wasm-bindgen-test (`just wasm-test`), from the same source as the native run.
#[cfg(target_arch = "wasm32")]
use wasm_bindgen_test::wasm_bindgen_test as test;

#[path = "seeded/grants.rs"]
mod grants;
#[path = "seeded/sim.rs"]
mod sim;

use std::collections::BTreeMap;

use sim::{Sim, seeds};

#[test]
fn random_histories_keep_every_invariant() {
    let mut total: BTreeMap<&'static str, usize> = BTreeMap::new();
    for seed in seeds() {
        let mut sim = Sim::new(seed);
        for _ in 0..160 {
            sim.step();
            sim.check();
        }
        for (what, n) in sim.hits.borrow().iter() {
            *total.entry(what).or_default() += n;
        }
    }
    // With the default number of seeds every one of these happens; a replay of one seed need not reach them.
    let many = seeds().len() >= 20;
    for what in [
        "clock_back",
        "evicted",
        "logout_ended",
        "pending",
        "pending_after_revoke",
        "refused_denied",
        "refused_by_bound",
        "active",
        "active_after_revoke",
        "allow_again",
        "confirmed",
        "failed",
        "disabled",
        "expired_or_unknown",
    ] {
        let reached = total.get(what).copied().unwrap_or(0) > 0;
        assert!(!many || reached, "no history reached {what}: {total:?}");
    }
}

#[test]
fn the_same_seed_makes_the_same_history() {
    let run = |seed: u64| {
        let mut sim = Sim::new(seed);
        for _ in 0..80 {
            sim.step();
        }
        (0..3)
            .map(|p| format!("{:?}", sim.grants(p)))
            .collect::<Vec<_>>()
    };
    assert_eq!(run(7), run(7));
    assert_ne!(run(7), run(8));
}
