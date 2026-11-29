//! The wait before a refused `subscribe` is sent again is spread, like a reconnect (`reconnect_jitter.rs`): when the server
//! names a wait the app never sends earlier than that, and adds up to a quarter of it; when the server names none the
//! fixed second becomes a wait in `[500, 1000]` ms. The extra is a pure function of the actor, the last instant the app saw
//! and the number of the retry. The number of retries and the cut of a named wait at 30 s are as they were.

// Under WASM these tests run through wasm-bindgen-test (`just wasm-test`), from the same source as the native run.
#[cfg(target_arch = "wasm32")]
use wasm_bindgen_test::wasm_bindgen_test as test;

use meldframe_app::link::jitter::seed;
use meldframe_app::link::subscribe::{
    MAX_RETRY_AFTER_MS, MAX_SUBSCRIBE_RETRIES, MAX_SUBSCRIBE_WAIT_MS, retry_wait,
};
use meldframe_app::{Action, App, Effect, Frame};
use meldframe_app_model::Wire;
use serde_json::json;
use std::collections::BTreeSet;

mod common;
use common::doc;

fn seeds(n: u64) -> impl Iterator<Item = u64> {
    (0..n).map(|i| seed("user:me", i.wrapping_mul(7_919)))
}

#[test]
fn a_named_wait_is_never_shortened_and_grows_by_at_most_a_quarter() {
    for named in [
        0,
        1,
        3,
        100,
        500,
        2_000,
        29_999,
        30_000,
        30_001,
        40_000,
        u64::MAX,
    ] {
        let base = named.min(MAX_RETRY_AFTER_MS);
        for attempt in 1..=MAX_SUBSCRIBE_RETRIES {
            for s in seeds(500) {
                let w = retry_wait(Some(named), s, attempt);
                assert!(
                    w >= base && w <= base + base / 4,
                    "named {named}, try {attempt}: {w} outside [{base}, {}]",
                    base + base / 4
                );
                assert!(w <= MAX_SUBSCRIBE_WAIT_MS);
            }
        }
    }
    assert_eq!(MAX_SUBSCRIBE_WAIT_MS, 60_000);
}

#[test]
fn with_no_named_wait_the_second_becomes_half_a_second_to_a_second() {
    for attempt in 1..=MAX_SUBSCRIBE_RETRIES {
        for s in seeds(1_000) {
            assert!((500..=1_000).contains(&retry_wait(None, s, attempt)));
        }
    }
}

#[test]
fn the_same_inputs_give_the_same_wait() {
    for s in seeds(200) {
        for named in [None, Some(0), Some(2_000), Some(u64::MAX)] {
            assert_eq!(retry_wait(named, s, 2), retry_wait(named, s, 2));
        }
    }
}

#[test]
fn a_herd_is_spread_over_the_window() {
    // Named 4,000: the window is [4000, 5000]. None: [500, 1000]. Ten buckets, all used, none over a quarter.
    for (named, lo, width) in [(Some(4_000), 4_000u64, 1_000u64), (None, 500, 500)] {
        let waits: Vec<u64> = seeds(1_000).map(|s| retry_wait(named, s, 1)).collect();
        let (min, max) = (*waits.iter().min().unwrap(), *waits.iter().max().unwrap());
        assert!((max - min) * 10 >= width * 8, "{named:?}: {min}..{max}");
        let mut buckets = [0u32; 10];
        for w in &waits {
            buckets[(((w - lo) * 10) / (width + 1)) as usize] += 1;
        }
        assert!(
            buckets.iter().all(|n| *n > 0 && *n < 250),
            "{named:?}: {buckets:?}"
        );
    }
}

#[test]
fn the_retries_of_one_refusal_do_not_repeat_one_extra() {
    let extras: BTreeSet<u64> = (1..=MAX_SUBSCRIBE_RETRIES)
        .map(|attempt| retry_wait(Some(20_000), seed("user:me", 5), attempt) - 20_000)
        .collect();
    assert!(extras.len() >= 2, "{extras:?}");
}

fn marker(app: &mut App, now_ms: u64) {
    app.dispatch(Action::Frame {
        now_ms,
        frame: Frame::Resync {
            after_seq: 0,
            latest_seq: 3,
        },
    });
}

fn wake_after_refusal(actor: &str, at_ms: u64, retry_after_ms: Option<u64>) -> Vec<u64> {
    let mut app = App::new(actor, "c0", 1, doc(), 0).unwrap();
    app.dispatch(Action::Start { now_ms: at_ms });
    app.dispatch(Action::Connected { now_ms: at_ms });
    marker(&mut app, at_ms);
    let mut frame = json!({"type": "error", "id": "s1", "message": "m", "retryable": true, "code": "rate_limited"});
    if let Some(ms) = retry_after_ms {
        frame["retryAfterMs"] = json!(ms);
    }
    app.dispatch(Action::Wire {
        wire: Wire::SubscribeRefused {
            now_ms: at_ms,
            text: frame.to_string(),
        },
    })
    .iter()
    .filter_map(|e| match e {
        Effect::WakeAfter { after_ms } => Some(*after_ms),
        _ => None,
    })
    .collect()
}

#[test]
fn the_app_waits_what_the_server_named_plus_a_little() {
    let w = wake_after_refusal("user:me", 2_000, Some(2_000));
    assert_eq!(w.len(), 1);
    assert!((2_000..=2_500).contains(&w[0]), "{w:?}");
    let w = wake_after_refusal("user:me", 2_000, None);
    assert_eq!(w.len(), 1);
    assert!((500..=1_000).contains(&w[0]), "{w:?}");
    let w = wake_after_refusal("user:me", 2_000, Some(9_007_199_254_740_991));
    assert!((30_000..=37_500).contains(&w[0]), "{w:?}");
}

#[test]
fn a_scripted_session_gives_the_same_wait_every_time() {
    assert_eq!(
        wake_after_refusal("agent:dev", 7_777, Some(3_000)),
        wake_after_refusal("agent:dev", 7_777, Some(3_000))
    );
}

#[test]
fn clients_refused_at_different_instants_wait_different_extras() {
    let waits: BTreeSet<u64> = (0..100)
        .map(|i| wake_after_refusal("agent:dev", 50_000 + 9 * i, Some(4_000))[0])
        .collect();
    assert!(waits.len() >= 40, "{} different waits", waits.len());
}
