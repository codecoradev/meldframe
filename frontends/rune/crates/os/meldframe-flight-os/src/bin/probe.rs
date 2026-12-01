//! A helper of the tests of this crate: `meldframe-flight-probe <dir> <mode>` starts a run in `<dir>`, installs the
//! hooks, logs an event that holds a token and the name of a document, and then crashes in the way `<mode>` names.
//! It is not part of the product.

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
    let (Some(dir), Some(mode)) = (args.get(1), args.get(2)) else {
        eprintln!("usage: meldframe-flight-probe <dir> <mode>");
        std::process::exit(2);
    };
    let store = DirStore::new(dir).expect("store");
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
            eprintln!("unknown mode {other}");
            std::process::exit(2);
        }
    }
}
