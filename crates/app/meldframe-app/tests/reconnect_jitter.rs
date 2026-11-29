//! The wait before a reconnect, and before a retryable op is sent again, is spread over a window ("equal jitter"), so that
//! the clients of a server that restarted do not all come back at the same instants. The window is `[base / 2, base]`
//! where `base` is the plain schedule (`backoff`: 1 s, doubling, at most 30 s); the point inside it is a pure function of
//! the actor, the last instant the app saw and the step. The app layer reads no clock and no random source.

// Under WASM these tests run through wasm-bindgen-test (`just wasm-test`), from the same source as the native run.
#[cfg(target_arch = "wasm32")]
use wasm_bindgen_test::wasm_bindgen_test as test;

use meldframe_app::link::jitter::seed;
use meldframe_app::link::timing::{backoff, jittered_backoff};
use meldframe_app::{Action, App, Effect, Frame};
use std::collections::BTreeSet;

mod common;
use common::doc;

const CAP_MS: u64 = 30_000;

/// Seeds that are far apart and not in any order, from the same mixer the app uses for the actor and the time.
fn seeds(n: u64) -> impl Iterator<Item = u64> {
    (0..n).map(|i| seed("user:me", i.wrapping_mul(7_919)))
}

#[test]
fn the_delay_stays_in_the_upper_half_of_the_plain_schedule_and_under_the_cap() {
    for step in 1..=12 {
        let base = backoff(step);
        for s in seeds(2_000) {
            let d = jittered_backoff(step, s);
            assert!(
                d >= base / 2 && d <= base,
                "step {step}: {d} is outside [{}, {base}]",
                base / 2
            );
            assert!(d <= CAP_MS, "step {step}: {d} is over the cap");
            assert!(d >= 500, "step {step}: {d} is under 500 ms");
        }
    }
}

#[test]
fn the_first_step_is_between_half_a_second_and_a_second() {
    for s in seeds(2_000) {
        let d = jittered_backoff(1, s);
        assert!((500..=1_000).contains(&d), "{d}");
    }
}

#[test]
fn the_same_inputs_give_the_same_delay() {
    for step in 1..=12 {
        for s in seeds(200) {
            assert_eq!(jittered_backoff(step, s), jittered_backoff(step, s));
        }
    }
    assert_eq!(seed("user:me", 42), seed("user:me", 42));
    assert_eq!(seed("", 0), seed("", 0));
}

#[test]
fn a_herd_of_one_step_covers_the_whole_window() {
    for step in [1, 3, 6] {
        let base = backoff(step);
        let (lo, width) = (base / 2, base - base / 2);
        let delays: Vec<u64> = seeds(1_000).map(|s| jittered_backoff(step, s)).collect();
        let min = *delays.iter().min().unwrap();
        let max = *delays.iter().max().unwrap();
        assert!(
            (max - min) * 10 >= width * 8,
            "step {step}: the delays cover {}..{} of {lo}..{base}",
            min,
            max
        );
        // Ten equal buckets across the window: every one is used, none holds more than a quarter of the herd.
        let mut buckets = [0u32; 10];
        for d in &delays {
            let i = (((d - lo) * 10) / (width + 1)) as usize;
            buckets[i] += 1;
        }
        for (i, n) in buckets.iter().enumerate() {
            assert!(
                *n > 0 && *n < 250,
                "step {step}: bucket {i} holds {n} of 1000 ({buckets:?})"
            );
        }
    }
}

#[test]
fn the_window_never_shrinks_as_the_step_grows() {
    let mut last = (0, 0);
    for step in 1..=12 {
        let base = backoff(step);
        let window = (base / 2, base);
        assert!(window.0 >= last.0 && window.1 >= last.1, "step {step}");
        last = window;
        let top = seeds(500).map(|s| jittered_backoff(step, s)).max().unwrap();
        assert!(top <= base);
    }
    // For one client the delay grows with the step while the plain schedule doubles (steps 1 to 5: each window starts
    // where the one before it ends).
    for s in seeds(500) {
        let run: Vec<u64> = (1..=5).map(|step| jittered_backoff(step, s)).collect();
        assert!(run.windows(2).all(|w| w[0] <= w[1]), "{run:?}");
    }
}

#[test]
fn a_seed_follows_the_actor_and_the_instant() {
    assert_ne!(seed("user:me", 1_000), seed("user:me", 1_001));
    assert_ne!(seed("user:me", 1_000), seed("user:you", 1_000));
    assert_ne!(seed("agent:a", 5), seed("agent:b", 5));
}

fn reconnect_waits(fx: &[Effect]) -> Vec<u64> {
    fx.iter()
        .filter_map(|e| match e {
            Effect::Reconnect { after_ms } => Some(*after_ms),
            _ => None,
        })
        .collect()
}

/// An app that went live at `at_ms`, dropped, and failed `drops` times in a row; the waits it asked for.
fn waits_after_drops(actor: &str, at_ms: u64, drops: usize) -> Vec<u64> {
    let mut app = App::new(actor, "c0", 1, doc(), 0).unwrap();
    app.dispatch(Action::Start { now_ms: at_ms });
    app.dispatch(Action::Connected { now_ms: at_ms });
    let mut waits = reconnect_waits(&app.dispatch(Action::Disconnected {}));
    for i in 1..drops {
        app.dispatch(Action::Reconnect {
            now_ms: at_ms + 1_000 * i as u64,
        });
        waits.extend(reconnect_waits(&app.dispatch(Action::Disconnected {})));
    }
    waits
}

#[test]
fn a_dropped_connection_waits_inside_the_window_of_each_step() {
    let waits = waits_after_drops("user:me", 1_234, 8);
    assert_eq!(waits.len(), 8);
    for (i, w) in waits.iter().enumerate() {
        let base = backoff(i as u32 + 1);
        assert!(
            *w >= base / 2 && *w <= base && *w <= CAP_MS && *w >= 500,
            "failure {}: {w} outside [{}, {base}]",
            i + 1,
            base / 2
        );
    }
    assert!((500..=1_000).contains(&waits[0]));
}

#[test]
fn a_scripted_session_gives_the_same_schedule_every_time() {
    assert_eq!(
        waits_after_drops("user:me", 1_234, 8),
        waits_after_drops("user:me", 1_234, 8)
    );
}

#[test]
fn clients_that_fail_at_different_instants_do_not_wait_the_same_time() {
    // One hundred tabs of the same actor lose the server within a second of one another: the first wait is spread.
    let firsts: BTreeSet<u64> = (0..100)
        .map(|i| waits_after_drops("agent:dev", 50_000 + 9 * i, 1)[0])
        .collect();
    assert!(
        firsts.len() >= 40,
        "only {} different waits for 100 clients",
        firsts.len()
    );
    assert!(firsts.iter().all(|w| (500..=1_000).contains(w)));
}

#[test]
fn a_silent_connection_seeds_the_wait_with_the_tick_that_found_it_silent() {
    let wait = |tick_ms: u64| {
        let mut app = App::new("user:me", "c0", 1, doc(), 0).unwrap();
        app.dispatch(Action::Start { now_ms: 0 });
        app.dispatch(Action::Connected { now_ms: 0 });
        reconnect_waits(&app.dispatch(Action::Tick { now_ms: tick_ms }))
    };
    let a = wait(46_000);
    assert_eq!(a.len(), 1);
    assert!((500..=1_000).contains(&a[0]));
    assert_eq!(a, wait(46_000));
    let spread: BTreeSet<u64> = (0..50).flat_map(|i| wait(46_000 + 13 * i)).collect();
    assert!(spread.len() >= 20, "{} different waits", spread.len());
}

fn op_wakes(fx: &[Effect]) -> Vec<u64> {
    fx.iter()
        .filter_map(|e| match e {
            Effect::WakeAfter { after_ms } => Some(*after_ms),
            _ => None,
        })
        .collect()
}

#[test]
fn an_op_that_is_sent_again_waits_inside_the_window_of_its_try() {
    let mut app = App::new("user:me", "c0", 1, doc(), 0).unwrap();
    app.dispatch(Action::Connected { now_ms: 0 });
    let fx = app.dispatch(Action::Move {
        id: "r1".into(),
        x: 3.0,
        y: 0.0,
    });
    let key = fx
        .iter()
        .find_map(|e| match e {
            Effect::SendOps { ops } => Some(ops[0].key.clone()),
            _ => None,
        })
        .unwrap();
    let mut now = 10_000;
    for attempt in 1..=3u32 {
        let fx = app.dispatch(Action::Frame {
            now_ms: now,
            frame: Frame::Rejected {
                key: key.clone(),
                code: "quota_exceeded".into(),
                retryable: true,
            },
        });
        let wakes = op_wakes(&fx);
        assert_eq!(wakes.len(), 1);
        let base = backoff(attempt);
        assert!(
            wakes[0] >= base / 2 && wakes[0] <= base,
            "try {attempt}: {} outside [{}, {base}]",
            wakes[0],
            base / 2
        );
        now += 10_000;
        app.dispatch(Action::Tick { now_ms: now });
    }
}
