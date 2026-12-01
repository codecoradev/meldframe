//! A helper of the tests of this crate: `meldframe-flight-probe <dir> <mode>` starts a run in `<dir>`, installs the
//! hooks, logs an event that holds a token and the name of a document, and then crashes in the way `<mode>` names.
//! It is not part of the product. The panic modes and `recorder` run everywhere; the modes that raise a signal or make a
//! real fault are Unix only (`sys`, below), and on another system they answer "unknown mode".

// The signal modes make a real fault, which takes `unsafe`.
#![allow(unsafe_code)]

use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex};

use meldframe_flight::{BuildInfo, Event, Flight, Kind, RunId, Scrubber, Value};
use meldframe_flight_os::{DirStore, PanicOptions, install_panic_hook};

const TOKEN: &str = "mf_dev_0123456789abcdef0123456789abcdef";

/// A destructor that panics: with a panic already unwinding, that is a double panic.
struct Bomb;

impl Drop for Bomb {
    fn drop(&mut self) {
        panic!("second panic from a destructor, Q3 revenue plan");
    }
}

fn main() {
    let args: Vec<String> = std::env::args().collect();
    if args.get(2).map(String::as_str) == Some("recorder") {
        return recorder_mode(&args);
    }
    let (Some(dir), Some(mode)) = (args.get(1), args.get(2)) else {
        eprintln!("usage: meldframe-flight-probe <dir> <mode>");
        std::process::exit(2);
    };
    let store = DirStore::new(dir).expect("store");
    let for_signals = store.clone();
    let build = BuildInfo::new("1.2.3", "abcdef0123456789", "x86_64-linux");
    let mut flight =
        Flight::start(store, RunId::from_start(1), build, Scrubber::new(), 0).expect("start");
    let why =
        format!("failed to open Q3 revenue plan confidential.fig, Authorization: Bearer {TOKEN}");
    flight
        .event(Event::new(1, Kind::Error).with("why", Value::untrusted(why)))
        .expect("event");
    let flight = Arc::new(Mutex::new(flight));
    let ticks = Arc::new(AtomicU64::new(10));
    let clock = Arc::clone(&ticks);
    let options = PanicOptions {
        first_line: mode.ends_with("-dev"),
    };
    // A hook of our own stands in for the one a program had before: ours must call it.
    std::panic::set_hook(Box::new(|_| eprintln!("previous hook ran")));
    install_panic_hook(
        Arc::clone(&flight),
        Arc::new(move || clock.fetch_add(1, Ordering::Relaxed)),
        options,
    );
    let run = RunId::from_start(1);
    let build = BuildInfo::new("1.2.3", "abcdef0123456789", "x86_64-linux");
    sys::install(mode, &for_signals, &run, &build);
    let secret = format!("failed to open Q3 revenue plan confidential.fig token={TOKEN}");
    match mode.trim_end_matches("-dev") {
        "panic-main" => panic!("{secret}"),
        "panic-thread" => {
            let t = std::thread::Builder::new()
                .name("export Q3 revenue plan confidential.fig".into())
                .spawn(move || panic!("{secret}"))
                .expect("spawn");
            assert!(t.join().is_err());
        }
        "panic-locked" => {
            let shared = Arc::clone(&flight);
            let t = std::thread::spawn(move || {
                let _guard = shared.lock().expect("lock");
                panic!("{secret}");
            });
            assert!(t.join().is_err());
        }
        "double-panic" => {
            let _bomb = Bomb;
            panic!("{secret}");
        }
        "panic-many" => {
            for _ in 0..12 {
                let s = secret.clone();
                assert!(std::thread::spawn(move || panic!("{s}")).join().is_err());
            }
        }
        other => {
            if !sys::run(other, dir, &for_signals, &run, &build) {
                eprintln!("unknown mode {other}");
                std::process::exit(2);
            }
        }
    }
}

/// The modes that raise a signal or make a real fault: Unix only.
#[cfg(unix)]
mod sys {
    use super::*;
    use meldframe_flight_os::install_signal_handler;

    /// Installs the signal handler for the modes that need it.
    pub fn install(mode: &str, store: &DirStore, run: &RunId, build: &BuildInfo) {
        if mode.starts_with("signal-")
            || mode.starts_with("real-")
            || mode.starts_with("overflow-")
            || mode == "install-twice"
        {
            let guard = install_signal_handler(store, run, build).expect("install the handler");
            guard.note_tick(42);
        }
    }

    /// Runs the mode `mode`; false when it is not one of these.
    pub fn run(mode: &str, dir: &str, store: &DirStore, run: &RunId, build: &BuildInfo) -> bool {
        let for_signals = store;
        match mode {
            "signal-two-threads" => {
                let barrier = Arc::new(std::sync::Barrier::new(2));
                let threads: Vec<_> = (0..2)
                    .map(|_| {
                        let b = Arc::clone(&barrier);
                        std::thread::spawn(move || {
                            b.wait();
                            raise(libc::SIGSEGV);
                        })
                    })
                    .collect();
                for t in threads {
                    let _ = t.join();
                }
            }
            "install-twice" => println!(
                "second install: {:?}",
                install_signal_handler(for_signals, run, build).map(|_| ())
            ),
            "signal-no-dir" => {
                std::fs::remove_dir_all(for_signals.run_path(run)).expect("remove the run");
                raise(libc::SIGSEGV);
            }
            "signal-part-link" => {
                // The half-written name is a link to a file elsewhere: the handler must not write through it.
                let outside = std::path::Path::new(dir).join("outside.txt");
                std::fs::write(&outside, "keep").expect("outside");
                std::os::unix::fs::symlink(
                    &outside,
                    for_signals.run_path(run).join("report-signal.json.part"),
                )
                .expect("link");
                raise(libc::SIGSEGV);
            }
            "signal-fsize" => {
                // A file size limit of 10 bytes: the write of the report is cut short (SIGXFSZ ignored, so it is an error).
                // SAFETY: `signal` and `setrlimit` take plain values; the limit applies to this process only.
                unsafe {
                    libc::signal(libc::SIGXFSZ, libc::SIG_IGN);
                    let limit = libc::rlimit {
                        rlim_cur: 10,
                        rlim_max: 10,
                    };
                    libc::setrlimit(libc::RLIMIT_FSIZE, &limit);
                }
                raise(libc::SIGSEGV);
            }
            "signal-fifo" | "signal-fifo-reader" => {
                // A named pipe where the handler writes: with no reader an `open` for writing would wait for ever; with a
                // reader it is not a file. Either way the handler must give up, not hang.
                let part = for_signals.run_path(run).join("report-signal.json.part");
                let c = std::ffi::CString::new(std::os::unix::ffi::OsStrExt::as_bytes(
                    part.as_os_str(),
                ))
                .expect("path");
                // SAFETY: `c` is a NUL-terminated path.
                assert_eq!(unsafe { libc::mkfifo(c.as_ptr(), 0o600) }, 0);
                if mode == "signal-fifo-reader" {
                    let reader = std::os::unix::fs::OpenOptionsExt::custom_flags(
                        std::fs::OpenOptions::new().read(true),
                        libc::O_NONBLOCK,
                    )
                    .open(&part)
                    .expect("reader");
                    std::mem::forget(reader);
                }
                raise(libc::SIGSEGV);
            }
            "unhandled-segv" => {
                // SAFETY: not sound, on purpose, as in `real-segv`.
                unsafe { std::ptr::write_volatile(std::ptr::null_mut::<u8>(), 1) };
            }
            "real-segv" => {
                // SAFETY: not sound, on purpose: a write through a null pointer is the fault under test.
                unsafe { std::ptr::write_volatile(std::ptr::null_mut::<u8>(), 1) };
            }
            "overflow-thread" => {
                let _ = std::thread::spawn(|| recurse(0)).join();
            }
            "overflow-main" => {
                recurse(0);
            }
            m if m.starts_with("signal-") => {
                let sig = match &m["signal-".len()..] {
                    "SEGV" => libc::SIGSEGV,
                    "BUS" => libc::SIGBUS,
                    "ILL" => libc::SIGILL,
                    "FPE" => libc::SIGFPE,
                    "ABRT" => libc::SIGABRT,
                    _ => std::process::exit(2),
                };
                raise(sig);
            }
            _ => return false,
        }
        true
    }

    fn raise(sig: i32) {
        // SAFETY: `raise` takes a signal number and nothing else.
        unsafe { libc::raise(sig) };
    }

    /// Endless recursion that uses stack at every step, so that it ends in an overflow.
    #[allow(unconditional_recursion)]
    fn recurse(n: u64) -> u64 {
        let frame = [n; 128];
        std::hint::black_box(&frame);
        recurse(n + 1) + frame[7]
    }
}

#[cfg(not(unix))]
mod sys {
    use super::*;

    pub fn install(_: &str, _: &DirStore, _: &RunId, _: &BuildInfo) {}

    pub fn run(_: &str, _: &str, _: &DirStore, _: &RunId, _: &BuildInfo) -> bool {
        false
    }
}

/// `recorder <hold_ms>`: starts a `Recorder` in the directory, holds it for `hold_ms`, logs an event, ends the run and prints
/// its name. For the test that starts many of these at once.
fn recorder_mode(args: &[String]) {
    use meldframe_flight_os::{Recorder, RecorderConfig};
    let hold: u64 = args.get(3).and_then(|h| h.parse().ok()).unwrap_or(0);
    let build = BuildInfo::new("1.2.3", "abcdef0123456789", "x86_64-linux");
    let mut config = RecorderConfig::new(std::path::PathBuf::from(&args[1]), build);
    config.install_hooks = false;
    let recorder = match Recorder::start(config) {
        Ok(r) => r,
        Err(e) => {
            eprintln!("start failed: {e}");
            std::process::exit(3);
        }
    };
    std::thread::sleep(std::time::Duration::from_millis(hold));
    let wrote = recorder
        .with_flight(|f| f.event(Event::new(1, Kind::Notice).with("held", Value::Count(hold))));
    if let Err(e) = wrote {
        eprintln!("write failed: {e}");
        std::process::exit(4);
    }
    recorder.finish();
    println!("{}", recorder.run_name());
}
