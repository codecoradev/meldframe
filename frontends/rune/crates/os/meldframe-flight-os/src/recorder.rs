//! `Recorder`: the whole flight recorder of one process in one call, and where it keeps its files.

use std::path::PathBuf;
use std::sync::{Arc, Mutex, PoisonError};
use std::time::{Instant, SystemTime, UNIX_EPOCH};

use meldframe_flight::{BuildInfo, Event, Flight, RunId, Scrubber, Store, StoreError};

use crate::{
    Bundle, Clock, DirStore, GpuLossWatch, Outcome, PanicOptions, SharedFlight, SignalError,
    SignalGuard, build_bundle, install_panic_hook, install_signal_handler,
};

/// How many names a start tries when another process takes the one it chose.
const START_ATTEMPTS: u64 = 50;

/// The environment variable that names the directory, for a person who wants the files somewhere else.
pub const DIR_VARIABLE: &str = "MELDFRAME_FLIGHT_DIR";

/// How a [`Recorder`] starts.
#[derive(Debug)]
pub struct RecorderConfig {
    /// The root of the runs on disk.
    pub dir: PathBuf,
    pub build: BuildInfo,
    /// The scrubber of the process: the shell registers each secret it knows (a token) as a literal.
    pub scrubber: Scrubber,
    /// Keep a scrubbed first line of a panic message, the thread name and the text of the newest entries in a report: for
    /// a build for developers only ([`PanicOptions::first_line`]).
    pub first_line: bool,
    /// Install the panic hook and the signal handler. They are process-wide: a test that starts several recorders in one
    /// process turns this off.
    pub install_hooks: bool,
}

impl RecorderConfig {
    pub fn new(dir: PathBuf, build: BuildInfo) -> Self {
        Self {
            dir,
            build,
            scrubber: Scrubber::new(),
            first_line: false,
            install_hooks: true,
        }
    }
}

/// The recorder of a process: a run on disk, the panic hook and the signal handler over it, the watch of the GPU and the
/// support bundle. It is cheap to share by reference between threads.
pub struct Recorder {
    flight: SharedFlight<DirStore>,
    store: DirStore,
    dir: PathBuf,
    build: BuildInfo,
    scrubber: Scrubber,
    gpu: Mutex<GpuLossWatch>,
    signal: Option<SignalGuard>,
    started: Instant,
    run: String,
}

impl std::fmt::Debug for Recorder {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Recorder")
            .field("run", &self.run)
            .finish_non_exhaustive()
    }
}

impl Recorder {
    /// Starts a run in `config.dir` (the oldest runs the retention rule asks for are deleted first) and installs the hooks.
    /// An error is a store that could not start the run: the caller goes on without a recorder. A signal handler that
    /// this system does not have is not an error.
    pub fn start(config: RecorderConfig) -> Result<Self, StoreError> {
        // The directory is made absolute now: the signal handler opens its file by this path long after the start, when the
        // program may have changed its working directory.
        let dir = std::path::absolute(&config.dir).unwrap_or_else(|_| config.dir.clone());
        let store = DirStore::new(&dir)?.keep_live_runs();
        let started = Instant::now();
        let scrubber = config.scrubber;
        // Another process may start at the same moment and take the name this one chose: try the next, a few times.
        let mut attempt = 0;
        let (run, flight) = loop {
            let run = new_run_id(&store, attempt)?;
            match Flight::start(
                store.clone(),
                run.clone(),
                config.build.clone(),
                scrubber.clone(),
                0,
            ) {
                Ok(flight) => break (run, flight),
                Err(e) if e.0 == "run exists" && attempt < START_ATTEMPTS => attempt += 1,
                Err(e) => return Err(e),
            }
        };
        let run_name = run.as_str().to_owned();
        let flight: SharedFlight<DirStore> = Arc::new(Mutex::new(flight));
        let mut signal = None;
        if config.install_hooks {
            let clock: Clock = Arc::new(move || started.elapsed().as_millis() as u64);
            install_panic_hook(
                Arc::clone(&flight),
                clock,
                PanicOptions {
                    first_line: config.first_line,
                },
            );
            signal = match install_signal_handler(&store, &run, &config.build) {
                Ok(guard) => Some(guard),
                Err(SignalError::Unsupported) => None,
                Err(e) => return Err(StoreError(format!("the signal handler was refused: {e:?}"))),
            };
        }
        Ok(Self {
            flight,
            store,
            dir,
            build: config.build,
            scrubber,
            gpu: Mutex::new(GpuLossWatch::new()),
            signal,
            started,
            run: run_name,
        })
    }

    /// The directory of the runs, as an absolute path.
    pub fn dir(&self) -> &std::path::Path {
        &self.dir
    }

    /// The name of the run, which is its directory.
    pub fn run_name(&self) -> &str {
        &self.run
    }

    /// Milliseconds since the run started: the tick of every entry, and what the signal handler is told.
    pub fn tick(&self) -> u64 {
        let tick = self.started.elapsed().as_millis() as u64;
        if let Some(guard) = &self.signal {
            guard.note_tick(tick);
        }
        tick
    }

    /// Records an event. A store that fails loses the event and nothing else: the recorder never fails the app.
    pub fn event(&self, event: Event) {
        let _ = self.with_flight(|f| f.event(event));
    }

    /// Runs `f` on the recorder, waiting for its lock.
    pub fn with_flight<T>(&self, f: impl FnOnce(&mut Flight<DirStore>) -> T) -> T {
        f(&mut self.flight.lock().unwrap_or_else(PoisonError::into_inner))
    }

    /// The shared recorder, for a hook or a thread of the shell.
    pub fn shared(&self) -> &SharedFlight<DirStore> {
        &self.flight
    }

    /// Gives the watch what the window's GPU error says now (`AppHandle::window_error`); a report is written the first
    /// time it says something, and the answer says what became of it.
    pub fn poll_gpu(&self, error: Option<&str>) -> Option<Outcome> {
        let tick = self.tick();
        self.gpu
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .poll(&self.flight, tick, error)
    }

    /// The support bundle of the newest runs, this one included.
    pub fn bundle(&self) -> Result<Bundle, StoreError> {
        build_bundle(&self.store, &self.scrubber, &self.build)
    }

    /// Stops the run on purpose: a stop event and the end record.
    pub fn finish(&self) {
        let tick = self.tick();
        let _ = self.with_flight(|f| f.finish(tick));
    }
}

/// A run that starts now: the milliseconds since the epoch, and one more when that name is taken or older than the newest
/// run on disk, so that the names always sort oldest first.
fn new_run_id(store: &DirStore, attempt: u64) -> Result<RunId, StoreError> {
    let now = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(1, |d| d.as_millis() as u64)
        .max(1);
    let newest = store.runs()?.into_iter().map(|r| r.id).max();
    let mut start = now + attempt;
    if let Some(newest) = newest {
        let digits: u64 = newest
            .as_str()
            .trim_start_matches("run-")
            .parse()
            .unwrap_or(0);
        start = start.max(digits + 1);
    }
    Ok(RunId::from_start(start))
}

/// Where the runs go when nothing says otherwise, from the environment of this system (`default_dir_from` with the real one).
pub fn default_dir() -> Option<PathBuf> {
    let os = if cfg!(target_os = "macos") {
        "macos"
    } else if cfg!(windows) {
        "windows"
    } else if cfg!(unix) {
        "linux"
    } else {
        "other"
    };
    default_dir_from(os, &|k| std::env::var(k).ok())
}

/// The directory of the runs for `os` (`"linux"`, `"macos"` or `"windows"`) given `env`: the variable
/// [`DIR_VARIABLE`] if it is set and not empty; else, on Linux, `$XDG_STATE_HOME` (an absolute path only, as the
/// specification says) or `$HOME/.local/state`, then `meldframe/flight`; on macOS `$HOME/Library/Logs/Meldframe/flight`; on
/// Windows `%LOCALAPPDATA%/Meldframe/flight`. `None` when the system gives no home: the recorder is then off, which the
/// shell says, and is never a reason to fail.
pub fn default_dir_from(os: &str, env: &dyn Fn(&str) -> Option<String>) -> Option<PathBuf> {
    let get = |k: &str| env(k).filter(|v| !v.is_empty());
    if let Some(dir) = get(DIR_VARIABLE) {
        return Some(PathBuf::from(dir));
    }
    match os {
        "linux" => {
            let state = get("XDG_STATE_HOME")
                .filter(|p| p.starts_with('/'))
                .map(PathBuf::from)
                .or_else(|| get("HOME").map(|h| PathBuf::from(h).join(".local/state")))?;
            Some(state.join("meldframe").join("flight"))
        }
        "macos" => Some(PathBuf::from(get("HOME")?).join("Library/Logs/Meldframe/flight")),
        "windows" => Some(
            PathBuf::from(get("LOCALAPPDATA")?)
                .join("Meldframe")
                .join("flight"),
        ),
        _ => None,
    }
}
