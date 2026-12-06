//! The janitor (ADR-0022, "Storage"): what one pass removes and keeps, a store that cannot answer, and the loop that
//! passes at once and then every hour. The clock of a pass is the test's, so a day and ninety days are one call; the
//! loop runs on tokio's paused time with a store in memory and no socket (paused time and real sockets do not mix).

mod common;

use common::signin::*;
use common::signout::*;
use meldframe_auth::SessionLimits;
use meldframe_http_oidc::{AuthLog, JANITOR_EVERY, Janitor, MemoryLog, Swept};
use meldframe_identity::{IdentityError, MemoryIdentity};
use meldframe_identity_pg::{NewEvent, Recorded};
use std::sync::atomic::{AtomicU64, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;

const HOUR: u64 = 3600;
const DAY: u64 = 24 * HOUR;

#[tokio::test]
async fn a_pass_removes_what_a_lookup_would_not_find_and_nothing_else() {
    let r = rig().await;
    let mut a = Browser::new();
    a.sign_in(&r.w).await;
    let mut b = Browser::new();
    b.sign_in(&r.w).await;
    let cookie_b = b.session(&r.w).unwrap();
    // A login that is never finished leaves an attempt.
    let mut c = Browser::new();
    c.begin(&r.w, LOGIN).await;
    r.logout(&mut a, "").await;
    let janitor = r.w.routes.janitor();

    // Now: the ended session goes; the live session and the live attempt stay.
    let first = janitor.pass().expect("a pass");
    assert_eq!(
        first,
        Swept {
            sessions: 1,
            attempts: 0,
            events: 0
        }
    );
    assert!(r.live(&cookie_b).await);

    // A day and an hour later: the session is over its absolute limit and the attempt is long dead.
    r.w.time.advance(DAY + HOUR);
    let second = janitor.pass().expect("a pass");
    assert_eq!(
        second,
        Swept {
            sessions: 1,
            attempts: 1,
            events: 0
        }
    );
    assert!(!r.live(&cookie_b).await);

    // Nothing is left to remove.
    assert_eq!(janitor.pass().unwrap(), Swept::default());
}

#[tokio::test]
async fn events_are_kept_for_ninety_days_and_not_a_second_more() {
    let r = rig().await;
    let mut a = Browser::new();
    a.sign_in(&r.w).await;
    let written = r.w.log.events().len();
    assert!(written >= 1, "a sign-in writes a row");
    let janitor = r.w.routes.janitor();

    // Just inside the retention nothing is removed ...
    r.w.time.advance(90 * DAY);
    assert_eq!(janitor.pass().unwrap().events, 0);
    assert_eq!(r.w.log.events().len(), written);
    // ... and one second past it, the rows are.
    r.w.time.advance(1);
    assert_eq!(janitor.pass().unwrap().events, written as u64);
    assert!(r.w.log.events().is_empty());
}

#[tokio::test]
async fn a_store_that_cannot_answer_fails_the_pass_and_the_log_is_still_purged() {
    let r = rig().await;
    let mut a = Browser::new();
    a.sign_in(&r.w).await;
    let janitor = r.w.routes.janitor();
    r.w.time.advance(91 * DAY);
    poison(&r.w.store);

    assert_eq!(janitor.pass(), Err(IdentityError::Unavailable));
    assert!(
        r.w.log.events().is_empty(),
        "the log does not wait for the store"
    );

    heal(&r.w.store);
    assert_eq!(
        janitor.pass().unwrap().sessions,
        1,
        "the next pass does the rest"
    );
}

#[tokio::test]
async fn a_cadence_of_zero_is_refused() {
    let r = rig().await;
    let janitor = r.w.routes.janitor();
    assert!(janitor.clone().every(Duration::ZERO).is_none());
    assert!(janitor.every(Duration::from_secs(1)).is_some());
    assert_eq!(JANITOR_EVERY, Duration::from_secs(3600));
}

/// A log that counts its purges, which is how a test sees that a pass ran.
#[derive(Default)]
struct Counting {
    purges: AtomicUsize,
    inner: MemoryLog,
    last_now_ms: AtomicU64,
}

impl AuthLog for Counting {
    fn record(&self, event: &NewEvent, now_ms: u64) -> Result<Recorded, IdentityError> {
        self.inner.record(event, now_ms)
    }
    fn purge(&self, now_ms: u64) -> Result<u64, IdentityError> {
        self.last_now_ms.store(now_ms, Ordering::SeqCst);
        self.purges.fetch_add(1, Ordering::SeqCst);
        self.inner.purge(now_ms)
    }
}

/// Waits, in real time, until `count` purges were made: the pass runs on a blocking thread, which paused time does not
/// see.
async fn passes(log: &Counting, count: usize) {
    for _ in 0..400 {
        if log.purges.load(Ordering::SeqCst) >= count {
            return;
        }
        std::thread::sleep(Duration::from_millis(5));
        tokio::task::yield_now().await;
    }
    panic!(
        "expected {count} passes, got {}",
        log.purges.load(Ordering::SeqCst)
    );
}

fn loop_janitor(
    store: Arc<Mutex<MemoryIdentity>>,
    log: Arc<Counting>,
    clock: Arc<AtomicU64>,
) -> Janitor<MemoryIdentity> {
    let clock = Arc::new(move || clock.load(Ordering::SeqCst));
    Janitor::new(store, log, clock, SessionLimits::default())
}

#[tokio::test(start_paused = true)]
async fn the_loop_passes_at_once_and_then_once_for_each_cadence_at_the_clock_of_the_pass() {
    let store = Arc::new(Mutex::new(MemoryIdentity::new()));
    let log = Arc::new(Counting::default());
    let clock = Arc::new(AtomicU64::new(1_800_000_000_000));
    let task = tokio::spawn(loop_janitor(store, log.clone(), clock.clone()).run());

    passes(&log, 1).await;
    assert_eq!(log.last_now_ms.load(Ordering::SeqCst), 1_800_000_000_000);

    // Just short of an hour: no second pass.
    tokio::time::sleep(Duration::from_secs(3599)).await;
    std::thread::sleep(Duration::from_millis(50));
    tokio::task::yield_now().await;
    assert_eq!(log.purges.load(Ordering::SeqCst), 1);

    // The hour: the second, judged by the clock as it is then.
    clock.store(1_800_000_000_000 + HOUR * 1000, Ordering::SeqCst);
    tokio::time::sleep(Duration::from_secs(2)).await;
    passes(&log, 2).await;
    assert_eq!(
        log.last_now_ms.load(Ordering::SeqCst),
        1_800_000_000_000 + HOUR * 1000
    );

    // And another.
    tokio::time::sleep(Duration::from_secs(3600)).await;
    passes(&log, 3).await;
    task.abort();
}

#[tokio::test(start_paused = true)]
async fn a_pass_that_fails_does_not_stop_the_loop() {
    let store = Arc::new(Mutex::new(MemoryIdentity::new()));
    let log = Arc::new(Counting::default());
    let clock = Arc::new(AtomicU64::new(1_800_000_000_000));
    poison(&store);
    let janitor = loop_janitor(store.clone(), log.clone(), clock)
        .every(Duration::from_secs(60))
        .unwrap();
    let task = tokio::spawn(janitor.run());

    passes(&log, 1).await;
    tokio::time::sleep(Duration::from_secs(60)).await;
    passes(&log, 2).await;
    heal(&store);
    tokio::time::sleep(Duration::from_secs(60)).await;
    passes(&log, 3).await;
    assert!(!task.is_finished(), "the loop is still running");
    task.abort();
}
