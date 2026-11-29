//! A handle on the recorder of this process: cheap to clone, safe from any thread.

use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError, TryLockError};
use std::time::{Instant, SystemTime, UNIX_EPOCH};

use meldframe_flight::{
    BuildInfo, Event, Flight, Kind, ReportKind, RunId, Sample, Scrubber, StoreError, Value,
};

use crate::fs::FsStore;

/// How many times a start looks for a run name that is free (two starts in the same millisecond).
const START_TRIES: u64 = 8;

/// The scrubber that holds `secrets`. A value the scrubber refuses (see `Scrubber::add_literal`: 4 to 256 bytes, 64 at
/// most) is an error that says which one by its place and never shows it: a secret that is not removed is a leak that
/// the caller has to hear of.
pub(crate) fn scrubber_of(secrets: &[&str]) -> Result<Scrubber, StoreError> {
    let mut scrubber = Scrubber::new();
    for (n, secret) in secrets.iter().enumerate() {
        if !scrubber.add_literal(secret) {
            return Err(StoreError(format!(
                "secret number {} is refused: a secret has 4 to 256 bytes and at most 64 are kept",
                n + 1
            )));
        }
    }
    Ok(scrubber)
}

/// The recorder of this process. The tick of every call is the milliseconds since it started, read here (this crate
/// may read the clock; the rules crate may not).
#[derive(Debug, Clone)]
pub struct Recorder {
    flight: Arc<Mutex<Flight<FsStore>>>,
    started: Instant,
    pub(crate) scrubber: Scrubber,
    pub(crate) dir: PathBuf,
}

impl Recorder {
    /// Opens `dir`, applies the retention rule and starts a run. `secrets` are values the process holds (its token)
    /// that must never appear in a report, wherever they turn up; one that cannot be kept (shorter than 4 bytes, longer
    /// than 256, or more than 64) is an error and nothing is started. A run folder that cannot be read, and a run that
    /// could not be deleted, are noted in the log as events and do not stop the start.
    pub fn start(dir: &Path, build: BuildInfo, secrets: &[&str]) -> Result<Self, StoreError> {
        let scrubber = scrubber_of(secrets)?;
        let now = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map_or(0, |d| d.as_millis() as u64);
        let mut last = StoreError("start".into());
        for n in 0..START_TRIES {
            let store = FsStore::open(dir)?;
            let unreadable = store.unreadable_runs().len() as u64;
            match Flight::start(
                store,
                RunId::from_start(now + n),
                build.clone(),
                scrubber.clone(),
                0,
            ) {
                Ok(mut flight) => {
                    if unreadable > 0 {
                        let note = Event::new(0, Kind::Notice)
                            .with("unreadable_runs", Value::Count(unreadable));
                        flight.event(note)?;
                    }
                    return Ok(Self {
                        flight: Arc::new(Mutex::new(flight)),
                        started: Instant::now(),
                        scrubber,
                        dir: dir.to_path_buf(),
                    });
                }
                Err(e) => last = e,
            }
        }
        Err(last)
    }

    fn tick(&self) -> u64 {
        self.started.elapsed().as_millis() as u64
    }

    fn lock(&self) -> MutexGuard<'_, Flight<FsStore>> {
        self.flight.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// The directory the runs are in.
    pub fn root(&self) -> PathBuf {
        self.dir.clone()
    }

    /// The tick of "now", for a caller that stamps its own events.
    pub fn now(&self) -> u64 {
        self.tick()
    }

    /// Records an event built from the tick of now.
    pub fn event(&self, build: impl FnOnce(u64) -> Event) -> Result<(), StoreError> {
        let event = build(self.tick());
        self.lock().event(event)
    }

    pub fn sample(&self, sample: Sample) -> Result<(), StoreError> {
        self.lock().sample(sample)
    }

    /// Writes a report now.
    pub fn report(&self, kind: &ReportKind) -> Result<Option<String>, StoreError> {
        let tick = self.tick();
        self.lock().report(tick, kind)
    }

    /// Like [`Recorder::report`] for a caller that may run inside the recorder (a panic hook): it gives up when the
    /// lock is taken by another thread or by this one, instead of waiting for it.
    pub fn try_report(&self, kind: &ReportKind) -> Option<String> {
        let tick = self.tick();
        let mut guard = match self.flight.try_lock() {
            Ok(g) => g,
            Err(TryLockError::Poisoned(p)) => p.into_inner(),
            Err(TryLockError::WouldBlock) => return None,
        };
        guard.report(tick, kind).ok().flatten()
    }

    /// Stops the run on purpose.
    pub fn finish(&self) -> Result<(), StoreError> {
        let tick = self.tick();
        self.lock().finish(tick)
    }

    pub fn run(&self) -> RunId {
        self.lock().run().clone()
    }
}
