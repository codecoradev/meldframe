//! The contract cases for login attempts: read once, ten minutes, a cap of 1,000 live ones (ADR-0022).

use super::fixtures::{T0, attempt_name, new_attempt};
use meldframe_auth::SessionLimits;

use crate::{ATTEMPT_LIFE_MS, IdentityError, IdentityStore, MAX_LIVE_ATTEMPTS, ReturnTo};

/// An attempt begun is read back whole, once: the secrets and the time it began, then it is gone.
pub fn an_attempt_is_read_back_whole_and_once(store: &mut impl IdentityStore) {
    let attempt = crate::NewLoginAttempt::new(
        &"s".repeat(43),
        &"n".repeat(43),
        &"v".repeat(43),
        ReturnTo::from_query("/files/one"),
    )
    .unwrap();
    store.begin_login(&attempt_name(1), attempt, T0).unwrap();
    let taken = store
        .take_login(&attempt_name(1))
        .unwrap()
        .expect("the attempt");
    assert_eq!(taken.state(), "s".repeat(43));
    assert_eq!(taken.nonce(), "n".repeat(43));
    assert_eq!(taken.verifier(), "v".repeat(43));
    assert_eq!(taken.return_to().as_str(), "/files/one");
    assert_eq!(taken.created_ms(), T0);
    assert_eq!(store.take_login(&attempt_name(1)), Ok(None));
    assert_eq!(store.take_login(&attempt_name(2)), Ok(None));
}

/// A name that is taken is refused and the attempt that holds it is not replaced.
pub fn an_attempt_name_that_is_taken_is_refused_and_the_first_stays(
    store: &mut impl IdentityStore,
) {
    store
        .begin_login(&attempt_name(1), new_attempt(1), T0)
        .unwrap();
    assert_eq!(
        store.begin_login(&attempt_name(1), new_attempt(2), T0 + 1),
        Err(IdentityError::IdTaken)
    );
    let taken = store
        .take_login(&attempt_name(1))
        .unwrap()
        .expect("the first");
    assert_eq!(taken.state(), new_attempt(1).begun(T0).state());
    assert_eq!(taken.created_ms(), T0);
}

/// An attempt that expired is given back like any other (the login flow judges the age after it has compared the
/// state), and either way it is gone.
pub fn an_expired_attempt_is_given_back_once(store: &mut impl IdentityStore) {
    store
        .begin_login(&attempt_name(1), new_attempt(1), T0)
        .unwrap();
    let taken = store
        .take_login(&attempt_name(1))
        .unwrap()
        .expect("given back");
    assert!(!taken.is_live(T0 + ATTEMPT_LIFE_MS));
    assert!(taken.is_live(T0 + ATTEMPT_LIFE_MS - 1));
    assert_eq!(store.take_login(&attempt_name(1)), Ok(None));
}

fn fill(store: &mut impl IdentityStore, from: u32, count: usize, at: u64) {
    for n in from..from + u32::try_from(count).unwrap() {
        store
            .begin_login(&attempt_name(n), new_attempt(n), at)
            .unwrap();
    }
}

/// A store holds 1,000 live attempts and refuses the next, writes nothing for it, and takes one again once one is read.
pub fn the_thousand_and_first_live_attempt_is_refused(store: &mut impl IdentityStore) {
    fill(store, 0, MAX_LIVE_ATTEMPTS, T0);
    let extra = u32::try_from(MAX_LIVE_ATTEMPTS).unwrap();
    assert_eq!(
        store.begin_login(&attempt_name(extra), new_attempt(extra), T0 + 1),
        Err(IdentityError::AttemptsFull)
    );
    assert_eq!(store.take_login(&attempt_name(extra)), Ok(None));
    assert!(store.take_login(&attempt_name(0)).unwrap().is_some());
    store
        .begin_login(&attempt_name(extra), new_attempt(extra), T0 + 2)
        .unwrap();
}

/// Attempts that are no longer live do not count: at the instant the first thousand expire, a new one is taken.
pub fn attempts_that_are_no_longer_live_do_not_count_toward_the_cap(
    store: &mut impl IdentityStore,
) {
    fill(store, 0, MAX_LIVE_ATTEMPTS, T0);
    let extra = u32::try_from(MAX_LIVE_ATTEMPTS).unwrap();
    let last_live = T0 + ATTEMPT_LIFE_MS - 1;
    assert_eq!(
        store.begin_login(&attempt_name(extra), new_attempt(extra), last_live),
        Err(IdentityError::AttemptsFull)
    );
    let expired = T0 + ATTEMPT_LIFE_MS;
    store
        .begin_login(&attempt_name(extra), new_attempt(extra), expired)
        .unwrap();
}

/// An attempt from a clock that is ahead by more than the leeway is not live, so it does not count toward the cap
/// and cannot hold a slot for ever.
pub fn an_attempt_from_far_ahead_of_the_clock_does_not_count_toward_the_cap(
    store: &mut impl IdentityStore,
) {
    fill(store, 0, MAX_LIVE_ATTEMPTS, T0 + SessionLimits::SKEW_MS + 1);
    let extra = u32::try_from(MAX_LIVE_ATTEMPTS).unwrap();
    store
        .begin_login(&attempt_name(extra), new_attempt(extra), T0)
        .unwrap();
}

/// An attempt that is ahead of the clock by exactly the leeway is live and counts.
pub fn an_attempt_ahead_of_the_clock_by_the_leeway_counts_toward_the_cap(
    store: &mut impl IdentityStore,
) {
    fill(store, 0, MAX_LIVE_ATTEMPTS, T0 + SessionLimits::SKEW_MS);
    let extra = u32::try_from(MAX_LIVE_ATTEMPTS).unwrap();
    assert_eq!(
        store.begin_login(&attempt_name(extra), new_attempt(extra), T0),
        Err(IdentityError::AttemptsFull)
    );
}
