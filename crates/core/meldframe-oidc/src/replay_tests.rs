//! The boundaries of the replay set on raw ids, and a model of its rules: unit tests, so the set takes a bare `jti` and
//! `exp` here and no such way in is part of the library.

// Under WASM these tests run through wasm-bindgen-test (`just wasm-test`), from the same source as the native run.
#[cfg(target_arch = "wasm32")]
use wasm_bindgen_test::wasm_bindgen_test as test;

use crate::claims::LEEWAY_SECS;
use crate::replay::{MAX_REPLAY_ENTRIES, MAX_REPLAY_KEEP_SECS, ReplayError as E, ReplaySet};
use std::collections::HashMap;

/// The rules of `accept` on a raw `jti` and `exp`, with the stamp of the entry left out.
trait Raw {
    fn remember_unverified(&mut self, jti: &str, expires_at: u64, now: u64) -> Result<(), E>;
}

impl Raw for ReplaySet {
    fn remember_unverified(&mut self, jti: &str, expires_at: u64, now: u64) -> Result<(), E> {
        self.remember(jti, expires_at, now).map(|_| ())
    }
}

const T: u64 = 1_800_000_000;

#[test]
fn a_jti_is_taken_once_and_then_refused_for_as_long_as_its_token_could_be_read() {
    let mut set = ReplaySet::new();
    // exp is T + 100: the token is judged until T + 160, and the jti is kept until then.
    assert_eq!(set.remember_unverified("j-1", T + 100, T), Ok(()));
    for now in [T, T + 1, T + 100, T + 159] {
        assert_eq!(
            set.remember_unverified("j-1", T + 100, now),
            Err(E::Replayed),
            "{now}"
        );
    }
    // At T + 160 the token is expired for the verifier, and its jti is forgotten by the next call.
    assert_eq!(set.len(), 1);
    assert_eq!(
        set.remember_unverified("j-1", T + 100, T + 160),
        Err(E::Expired)
    );
    assert_eq!(set.remember_unverified("j-2", T + 300, T + 160), Ok(()));
    assert_eq!(set.len(), 1, "j-1 was forgotten at exp plus the leeway");
    // Another jti is another token.
    assert_eq!(set.remember_unverified("j-3", T + 300, T + 161), Ok(()));
    assert_eq!(set.len(), 2);
}

#[test]
fn a_replay_with_a_later_exp_keeps_the_jti_longer_and_one_with_an_earlier_exp_does_not_shorten_it()
{
    let mut set = ReplaySet::new();
    assert_eq!(set.remember_unverified("j", T + 10, T), Ok(()));
    // The same jti on a token that lives longer is refused, and from then on is kept for the longer life.
    assert_eq!(
        set.remember_unverified("j", T + 100, T + 5),
        Err(E::Replayed)
    );
    assert_eq!(set.remember_unverified("x", T + 200, T + 100), Ok(())); // the first window (T + 70) is over
    assert_eq!(
        set.remember_unverified("j", T + 100, T + 100),
        Err(E::Replayed)
    );
    assert_eq!(
        set.remember_unverified("j", T + 100, T + 159),
        Err(E::Replayed)
    );
    // A later token with an earlier exp does not shorten what is kept.
    assert_eq!(
        set.remember_unverified("j", T + 60, T + 101),
        Err(E::Replayed)
    );
    assert_eq!(
        set.remember_unverified("j", T + 100, T + 159),
        Err(E::Replayed)
    );
    assert_eq!(set.remember_unverified("y", T + 300, T + 160), Ok(()));
    assert_eq!(
        set.remember_unverified("j", T + 100, T + 160),
        Err(E::Expired)
    );
    assert_eq!(set.len(), 2, "j is gone: x and y remain");
}

#[test]
fn a_full_set_refuses_and_never_evicts_a_live_jti() {
    let mut set = ReplaySet::with_capacity(3).unwrap();
    for (i, jti) in ["a", "b", "c"].iter().enumerate() {
        assert_eq!(set.remember_unverified(jti, T + 100 + i as u64, T), Ok(()));
    }
    assert_eq!(set.remember_unverified("d", T + 100, T), Err(E::Full));
    assert_eq!(set.len(), 3);
    // None of the three was pushed out for the fourth: each is still a replay, and a replay says so even when full.
    for jti in ["a", "b", "c"] {
        assert_eq!(
            set.remember_unverified(jti, T + 100, T + 1),
            Err(E::Replayed),
            "{jti}"
        );
    }
    assert_eq!(set.remember_unverified("d", T + 100, T + 1), Err(E::Full));
    // Room comes from time passing and nothing else: `a` (exp T + 100) is forgotten at T + 160, so one place is free.
    assert_eq!(set.remember_unverified("d", T + 300, T + 160), Ok(()));
    assert_eq!(set.remember_unverified("e", T + 300, T + 160), Err(E::Full));
}

#[test]
fn a_set_of_the_full_size_takes_that_many_and_one_more_is_refused() {
    let mut set = ReplaySet::new();
    for i in 0..MAX_REPLAY_ENTRIES {
        assert_eq!(
            set.remember_unverified(&format!("j-{i}"), T + 100, T),
            Ok(())
        );
    }
    assert_eq!(set.len(), MAX_REPLAY_ENTRIES);
    assert_eq!(
        set.remember_unverified("one-more", T + 100, T),
        Err(E::Full)
    );
    assert_eq!(set.remember_unverified("j-0", T + 100, T), Err(E::Replayed));
    assert_eq!(set.len(), MAX_REPLAY_ENTRIES);
}

#[test]
fn a_jti_that_is_not_a_good_id_is_refused_and_remembers_nothing() {
    let mut set = ReplaySet::new();
    let long = "j".repeat(256);
    for bad in [
        "",
        long.as_str(),
        " ",
        "j ",
        " j",
        "a b",
        "j\n",
        "j\r\nX: y",
        "j\t",
        "j\u{0}",
        "j\u{7f}",
        "j\u{85}",
        "caf\u{e9}",
        "\u{ff4a}",
        "j\u{200b}",
        "j\u{202e}",
        "j\u{2028}",
        "\u{feff}j",
        "\u{1f600}",
    ] {
        assert_eq!(
            set.remember_unverified(bad, T + 100, T),
            Err(E::BadJti),
            "{bad:?}"
        );
    }
    assert!(set.is_empty());
    // The longest good one, and every visible ASCII character in one.
    assert_eq!(
        set.remember_unverified(&"j".repeat(255), T + 100, T),
        Ok(())
    );
    let all: String = (0x21u8..=0x7e).map(char::from).collect();
    assert_eq!(set.remember_unverified(&all, T + 100, T), Ok(()));
    assert_eq!(set.len(), 2);
}

#[test]
fn jtis_are_compared_to_the_byte_so_a_letters_case_makes_another_one() {
    let mut set = ReplaySet::new();
    for jti in [
        "abc", "ABC", "Abc", "abc.", "abc-", "abc_", "abcd", "ab", "0abc",
    ] {
        assert_eq!(set.remember_unverified(jti, T + 100, T), Ok(()), "{jti}");
    }
    assert_eq!(set.len(), 9);
    for jti in ["abc", "ABC", "Abc"] {
        assert_eq!(
            set.remember_unverified(jti, T + 100, T),
            Err(E::Replayed),
            "{jti}"
        );
    }
}

#[test]
fn a_token_that_is_not_in_the_window_of_a_verified_one_is_refused_and_remembers_nothing() {
    let mut set = ReplaySet::new();
    // A token verified at `now` has an `exp` at most `now` + 180, so its jti is kept until `now` + 240 at most.
    assert_eq!(set.remember_unverified("a", T + 180, T), Ok(()));
    assert_eq!(set.remember_unverified("b", T + 181, T), Err(E::TooFar));
    assert_eq!(
        set.remember_unverified("c", T + 1_000_000, T),
        Err(E::TooFar)
    );
    assert_eq!(set.remember_unverified("d", u64::MAX, T), Err(E::TooFar));
    // Behind the clock: a token past `exp` plus the leeway cannot be read, so there is nothing to remember.
    assert_eq!(
        set.remember_unverified("e", T - LEEWAY_SECS, T),
        Err(E::Expired)
    );
    assert_eq!(set.remember_unverified("f", T - LEEWAY_SECS + 1, T), Ok(()));
    assert_eq!(set.remember_unverified("g", 0, T), Err(E::Expired));
    assert_eq!(set.len(), 2);
    // No arithmetic overflows at the ends of the range.
    assert_eq!(
        set.remember_unverified("h", u64::MAX, u64::MAX),
        Err(E::Expired)
    );
    assert_eq!(set.remember_unverified("i", 0, 0), Ok(()));
    assert_eq!(set.remember_unverified("j", u64::MAX, 0), Err(E::TooFar));
}

#[test]
fn a_refusal_changes_nothing_but_the_housekeeping_and_the_lengthening_of_a_replay() {
    let mut set = ReplaySet::with_capacity(2).unwrap();
    assert_eq!(set.remember_unverified("a", T + 100, T), Ok(()));
    assert_eq!(set.remember_unverified("b", T + 100, T), Ok(()));
    let before = set.len();
    for (jti, exp) in [("", T + 100), ("c", T + 100), ("d", u64::MAX), ("e", 0)] {
        assert!(set.remember_unverified(jti, exp, T).is_err());
        assert_eq!(set.len(), before);
    }
    assert_eq!(set.remember_unverified("a", T + 100, T), Err(E::Replayed));
    assert_eq!(set.remember_unverified("b", T + 100, T), Err(E::Replayed));
    assert_eq!(set.len(), before);
}

#[test]
fn the_housekeeping_of_a_refused_call_removes_the_entries_whose_time_has_passed_and_no_other() {
    let mut set = ReplaySet::new();
    assert_eq!(set.remember_unverified("short", T + 10, T), Ok(())); // kept until T + 70
    assert_eq!(set.remember_unverified("long", T + 100, T), Ok(())); // kept until T + 160
    assert_eq!(set.len(), 2);
    // Still live at T + 69: nothing leaves, whatever the call comes to.
    assert_eq!(
        set.remember_unverified("long", T + 100, T + 69),
        Err(E::Replayed)
    );
    assert_eq!(
        set.remember_unverified("bad id", T + 100, T + 69),
        Err(E::BadJti)
    );
    assert_eq!(set.len(), 2);
    // At T + 70 `short` is past its time: a replay of the other entry is refused and `short` is gone with it.
    assert_eq!(
        set.remember_unverified("long", T + 100, T + 70),
        Err(E::Replayed)
    );
    assert_eq!(set.len(), 1);
    // A refusal for a token that is past its own time purges nothing: it is judged before the housekeeping.
    assert_eq!(set.remember_unverified("late", T, T + 70), Err(E::Expired));
    assert_eq!(set.len(), 1);
    // A refusal for a full set purges first, so it is made only when no entry could make room.
    let mut one = ReplaySet::with_capacity(1).unwrap();
    assert_eq!(one.remember_unverified("x", T + 10, T), Ok(()));
    assert_eq!(one.remember_unverified("y", T + 100, T + 69), Err(E::Full));
    assert_eq!(one.len(), 1);
    assert_eq!(one.remember_unverified("y", T + 100, T + 70), Ok(()));
    assert_eq!(one.len(), 1);
}

#[test]
fn a_clock_that_steps_back_forgets_nothing() {
    let mut set = ReplaySet::new();
    assert_eq!(set.remember_unverified("a", T + 100, T), Ok(()));
    // A call made at an earlier time purges nothing that a later one would keep.
    assert_eq!(
        set.remember_unverified("b", T + 100, T - 500),
        Err(E::TooFar)
    );
    assert_eq!(set.remember_unverified("b", T + 80, T - 100), Ok(()));
    assert_eq!(
        set.remember_unverified("a", T + 60, T - 100),
        Err(E::Replayed)
    );
    assert_eq!(set.len(), 2);
}

#[test]
fn the_debug_text_holds_no_jti() {
    let mut set = ReplaySet::new();
    set.remember_unverified("SECRET-JTI", T + 100, T).unwrap();
    let shown = format!("{set:?}");
    assert!(!shown.contains("SECRET") && shown.contains('1'), "{shown}");
}

/// A reference model of the rules, written the plain way: a map from jti to the time it is kept until.
struct Model {
    kept: HashMap<String, u64>,
    capacity: usize,
}

impl Model {
    fn remember(&mut self, jti: &str, exp: u64, now: u64) -> Result<(), E> {
        let keep = exp.saturating_add(LEEWAY_SECS);
        if keep <= now {
            return Err(E::Expired);
        }
        if keep > now.saturating_add(MAX_REPLAY_KEEP_SECS) {
            return Err(E::TooFar);
        }
        self.kept.retain(|_, k| *k > now);
        if let Some(k) = self.kept.get_mut(jti) {
            *k = (*k).max(keep);
            return Err(E::Replayed);
        }
        if self.kept.len() >= self.capacity {
            return Err(E::Full);
        }
        self.kept.insert(jti.to_owned(), keep);
        Ok(())
    }
}

#[test]
fn the_set_agrees_with_a_plain_model_over_a_long_run_of_calls() {
    // A xorshift stream, so the run is the same every time and needs no dependency.
    let mut x = 0x9e37_79b9_7f4a_7c15u64;
    let mut next = move |bound: u64| {
        x ^= x << 13;
        x ^= x >> 7;
        x ^= x << 17;
        x % bound
    };
    for capacity in [1usize, 3, 8, 50] {
        let mut set = ReplaySet::with_capacity(capacity).unwrap();
        let mut model = Model {
            kept: HashMap::new(),
            capacity,
        };
        let mut now = T;
        for step in 0..3000 {
            // Time mostly moves forward, sometimes a little back.
            now = if next(10) == 0 {
                now.saturating_sub(next(40))
            } else {
                now + next(30)
            };
            let jti = format!("j{}", next(25));
            let exp = (now + next(260)).saturating_sub(70);
            let got = set.remember_unverified(&jti, exp, now);
            assert_eq!(
                got,
                model.remember(&jti, exp, now),
                "capacity {capacity} step {step}: {jti} {exp} {now}"
            );
            assert!(set.len() <= capacity);
        }
    }
}
