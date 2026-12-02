//! The flight recorder of the native shell: started before the window and asked for its support bundle by a command.
//!
//! The flight recorder of the native shell (E8.5.4, rule D5): started before the window, asked for its support bundle by a
//! command, watched for a lost GPU, and forced to crash on purpose by the tests. Native only, and nothing here sends anything
//! anywhere (rule D3): the bundle is a file at a path the person gave.

use std::path::Path;
use std::sync::Arc;
use std::time::Duration;

use meldframe_flight::{BuildInfo, Event, Kind, Scrubber, StoreError, Value};
use meldframe_flight_os::{
    DirStore, ForceKind, GpuReason, Recorder, RecorderConfig, build_bundle, default_dir,
    write_bundle,
};
use meldframe_net::Config;
use rune::AppHandle;

use crate::State;

/// How often the GPU watch asks the window whether it failed.
const GPU_POLL: Duration = Duration::from_secs(1);
/// The variable that forces a crash, for the tests: `panic`, `signal` or `gpu-lost`.
pub const FORCE_VARIABLE: &str = "MELDFRAME_FLIGHT_FORCE";
/// The variable that gives the forced crash its message, which a test fills with a document name and a token.
pub const FORCE_TEXT_VARIABLE: &str = "MELDFRAME_FLIGHT_FORCE_TEXT";

/// The build of this binary: its version, no commit id (nothing injects one yet) and the platform.
fn build() -> BuildInfo {
    let platform = format!("{}-{}", std::env::consts::ARCH, std::env::consts::OS);
    BuildInfo::new(env!("CARGO_PKG_VERSION"), "unknown", &platform)
}

/// The scrubber of this process: the token of the environment is registered as a literal, so that no file the recorder
/// writes can carry it, whatever shape it has.
fn scrubber() -> Scrubber {
    let mut scrubber = Scrubber::new();
    if let Ok(config) = Config::from_process() {
        config.token.expose(&mut |token| {
            // A literal under 4 bytes is refused by the scrubber (it would cut ordinary words out of every message). The
            // server asks 16 bytes or more of a token, so this is a token that will not work, but it is said and not
            // silently left out.
            if !scrubber.add_literal(token) {
                eprintln!("flight recorder: the token is not registered with the scrubber (it is too short or not usable as one)");
            }
        });
    }
    scrubber
}

/// Starts the recorder in the directory of the system (`MELDFRAME_FLIGHT_DIR`, or the state directory). `None` when there is
/// none or the store cannot start: the app goes on without a recorder, and the reason is said once on the error stream.
pub fn start() -> Option<Arc<Recorder>> {
    let Some(dir) = default_dir() else {
        eprintln!("flight recorder off: no directory for it (set MELDFRAME_FLIGHT_DIR)");
        return None;
    };
    let mut config = RecorderConfig::new(dir, build());
    config.scrubber = scrubber();
    match Recorder::start(config) {
        Ok(recorder) => Some(Arc::new(recorder)),
        Err(e) => {
            eprintln!("flight recorder off: {e}");
            None
        }
    }
}

/// `--support-bundle <path>`: writes the bundle of the recorded runs to `path` and says so. `None` when `args` hold no such
/// command. The exit code otherwise: 0 when the file was written, 1 when it could not be, 2 for a command with no path. The
/// file is new (an existing one is refused), the command starts no run, and it is the person who sends it (rule D3).
pub fn support_bundle_command(args: &[String]) -> Option<i32> {
    // `--support-bundle <file>` and `--support-bundle=<file>`; anything else that begins with the name is a mistake, and
    // is refused and not passed on to the window, which would start as if nothing had been asked.
    let (at, inline) = args.iter().enumerate().find_map(|(i, a)| {
        if a == "--support-bundle" {
            Some((i, None))
        } else {
            a.strip_prefix("--support-bundle")
                .map(|rest| (i, Some(rest.strip_prefix('=').map(str::to_owned))))
        }
    })?;
    let path = match inline {
        None => args.get(at + 1).cloned(),
        Some(Some(value)) => Some(value),
        Some(None) => None,
    };
    let Some(path) = path.filter(|p| !p.is_empty()) else {
        eprintln!("usage: meldframe-desktop --support-bundle <file>");
        return Some(2);
    };
    let path = &path;
    let Some(dir) = default_dir() else {
        eprintln!("support bundle: no directory for the recorder (set MELDFRAME_FLIGHT_DIR)");
        return Some(1);
    };
    let result = DirStore::open_existing(dir)
        .map_err(|e| StoreError(format!("no recorded runs ({e})")))
        .and_then(|store| build_bundle(&store, &scrubber(), &build()))
        .and_then(|bundle| write_bundle(Path::new(path), &bundle).map(|()| bundle));
    match result {
        Ok(bundle) => {
            println!(
                "support bundle written to {path}: {} runs, {} files, {} bytes{}. Nothing was sent; send the file if you choose to.",
                bundle.runs,
                bundle.files,
                bundle.text.len(),
                if bundle.truncated {
                    ", cut to its size cap"
                } else {
                    ""
                }
            );
            Some(0)
        }
        Err(e) => {
            eprintln!("support bundle: {e}");
            Some(1)
        }
    }
}

/// What `MELDFRAME_FLIGHT_FORCE` asks for, if it is set: `Ok(None)` when it is not, an error for a value that is not a crash.
/// Only a build with the cargo feature `force-crash` looks at it (the tests of the recorder have it, through a
/// dev-dependency; the shipped binary has not): without it this is always `Ok(None)`.
#[cfg(not(feature = "force-crash"))]
pub fn forced() -> Result<Option<(ForceKind, String)>, String> {
    Ok(None)
}

/// See the build without the feature.
#[cfg(feature = "force-crash")]
pub fn forced() -> Result<Option<(ForceKind, String)>, String> {
    let Ok(value) = std::env::var(FORCE_VARIABLE) else {
        return Ok(None);
    };
    let kind = ForceKind::parse(&value).ok_or_else(|| {
        format!("{FORCE_VARIABLE} is `panic`, `signal` or `gpu-lost`, not {value:?}")
    })?;
    let text = std::env::var(FORCE_TEXT_VARIABLE).unwrap_or_else(|_| "forced crash".to_owned());
    Ok(Some((kind, text)))
}

/// Forces the crash `kind` through the recorder. A panic and a signal do not return. A lost GPU writes its report and the
/// run stops on purpose, then the process exits (there is no window to lose it in): the proof is the report.
pub fn force(recorder: &Recorder, kind: ForceKind, text: &str) {
    recorder.force(kind, text);
    recorder.finish();
    std::process::exit(0);
}

/// A thread that asks the window for its GPU error every second and gives the answer to the recorder's watch. It ends with
/// the process. What the answer is, and when Rune gives one, is `meldframe_flight_os::GpuLossWatch`'s note.
pub fn watch_gpu(recorder: Arc<Recorder>, handle: AppHandle<State>) {
    let _ = std::thread::Builder::new()
        .name("flight-gpu".into())
        .spawn(move || {
            loop {
                std::thread::sleep(GPU_POLL);
                recorder.poll_gpu(handle.window_error().as_deref());
            }
        });
}

/// A window that could not be made or that failed (`try_run` answered an error): the text is an error event of the log (made
/// safe, scrubbed and cut there, and left out of every report and bundle), and when it names the GPU
/// (`GpuReason::mentions_gpu`: a GPU, an adapter, wgpu, Vulkan, Metal, DX12) it also goes to the watch of the lost GPU, so that
/// a report is written. An error about the display or about an input or audio device is the event alone.
pub fn window_failed(recorder: &Recorder, error: &str) {
    let tick = recorder.tick();
    recorder.event(Event::new(tick, Kind::Error).with("window_failed", Value::untrusted(error)));
    if GpuReason::mentions_gpu(error) {
        recorder.poll_gpu(Some(error));
    }
}
