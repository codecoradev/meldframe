//! Seeded random histories against the memory adapter: three people, four clients, ten-odd kinds of call and a clock that
//! mostly moves forward and sometimes jumps back, with the invariants of ADR-0022 checked after every call. A failure
//! prints its seed; `MELDFRAME_SEED=<n>` replays one and `MELDFRAME_SEEDS=<n>` sets how many run (300 natively, 20
//! under WASM, where the environment does not reach a test). A written history (`seeded/script.rs`) reaches the rare states
//! that a short random run can miss.

// Under WASM these tests run through wasm-bindgen-test (`just wasm-test`), from the same source as the native run.
#[cfg(target_arch = "wasm32")]
use wasm_bindgen_test::wasm_bindgen_test as test;

#[path = "seeded/grants.rs"]
mod grants;
#[path = "seeded/script.rs"]
mod script;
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
    // A short run (20 seeds under WASM) reaches the common states; the rare ones, which need a chain of unlucky calls,
    // are asked of the default run (300) only. `a_written_history_reaches_every_state` asks all of them at any count.
    for (what, from) in COMMON
        .iter()
        .map(|w| (w, 20))
        .chain(RARE.iter().map(|w| (w, 300)))
    {
        let reached = total.get(what).copied().unwrap_or(0) > 0;
        assert!(
            seeds().len() < from || reached,
            "no history reached {what}: {total:?}"
        );
    }
}

/// States that 20 seeds reach by a wide margin (the least frequent, `disabled`, was hit 10 times in the failed nightly run).
const COMMON: [&str; 10] = [
    "clock_back",
    "evicted",
    "logout_ended",
    "pending",
    "refused_denied",
    "active",
    "allow_again",
    "confirmed",
    "disabled",
    "expired_or_unknown",
];

/// States that 20 seeds miss now and then (the call to the provider that fails 16 times running, a token held back by
/// a bound): the written history reaches them without chance.
const RARE: [&str; 4] = [
    "failed",
    "pending_after_revoke",
    "active_after_revoke",
    "refused_by_bound",
];

#[test]
fn a_written_history_reaches_every_state() {
    let mut sim = Sim::new(0);
    sim.scripted();
    let hits = sim.hits.borrow();
    for what in COMMON
        .iter()
        .chain(&RARE)
        .chain(&["refused_confirmed_early"])
    {
        assert!(
            hits.get(what).copied().unwrap_or(0) > 0,
            "the written history did not reach {what}: {hits:?}"
        );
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
