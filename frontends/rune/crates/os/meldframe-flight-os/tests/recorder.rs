//! `Recorder`: the whole recorder of a process in one call, and where it keeps its files.

use std::fs;
use std::path::PathBuf;
use std::sync::atomic::{AtomicU32, Ordering};

use meldframe_flight::{BuildInfo, Event, Kind, Scrubber, Store, Value};
use meldframe_flight_os::{Outcome, Recorder, RecorderConfig, default_dir_from};
use serde_json::Value as Json;

struct Tmp(PathBuf);

impl Tmp {
    fn new() -> Self {
        static N: AtomicU32 = AtomicU32::new(0);
        let dir = std::env::temp_dir().join(format!(
            "meldframe-recorder-{}-{}",
            std::process::id(),
            N.fetch_add(1, Ordering::Relaxed)
        ));
        let _ = fs::remove_dir_all(&dir);
        Tmp(dir)
    }
}

impl Drop for Tmp {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

fn config(tmp: &Tmp) -> RecorderConfig {
    let mut c = RecorderConfig::new(
        tmp.0.join("flight"),
        BuildInfo::new("1.2.3", "abcdef0123456789", "x86_64-linux"),
    );
    c.install_hooks = false;
    c
}

fn files(r: &Recorder) -> Vec<String> {
    r.with_flight(|f| {
        f.store()
            .files(f.run())
            .expect("files")
            .into_iter()
            .map(|i| i.name)
            .collect()
    })
}

#[test]
fn start_makes_a_run_with_its_record_and_finish_ends_it() {
    let tmp = Tmp::new();
    let r = Recorder::start(config(&tmp)).expect("start");
    assert_eq!(files(&r), ["events.jsonl", "meta.json"]);
    r.event(Event::new(r.tick(), Kind::Action).with("action", Value::Code("nudge")));
    let log = r.with_flight(|f| {
        String::from_utf8(f.store().read(f.run(), "events.jsonl").expect("log")).expect("utf8")
    });
    assert!(log.contains("\"nudge\""), "the event is in the log: {log}");
    r.finish();
    assert_eq!(files(&r), ["end.json", "events.jsonl", "meta.json"]);
}

#[test]
fn a_new_run_is_newer_than_every_run_on_disk_even_one_from_a_clock_that_was_ahead() {
    let tmp = Tmp::new();
    let mut store = meldframe_flight_os::DirStore::new(tmp.0.join("flight")).expect("store");
    let future = meldframe_flight::RunId::from_start(99_999_999_999_999);
    store.create_run(&future).expect("create");
    let r = Recorder::start(config(&tmp)).expect("start");
    assert!(
        r.run_name() > future.as_str(),
        "{} after {}",
        r.run_name(),
        future.as_str()
    );
}

#[test]
fn a_secret_the_shell_learns_later_is_removed_from_the_runs_already_on_disk() {
    let tmp = Tmp::new();
    let old = Recorder::start(config(&tmp)).expect("start");
    old.event(Event::new(1, Kind::Notice).with("who", Value::id("dev-token-value-1234")));
    old.finish();
    let mut scrubber = Scrubber::new();
    scrubber.add_literal("dev-token-value-1234");
    let mut c = config(&tmp);
    c.scrubber = scrubber;
    let now = Recorder::start(c).expect("start");
    let b = now.bundle().expect("bundle");
    assert!(
        b.text.contains(old.run_name()),
        "the old run is in the bundle"
    );
    assert!(!b.text.contains("dev-token-value-1234"), "{}", b.text);
}

#[test]
fn a_loss_reaches_a_report_and_the_bundle_holds_it_without_the_message() {
    let tmp = Tmp::new();
    let r = Recorder::start(config(&tmp)).expect("start");
    assert_eq!(r.poll_gpu(None), None);
    assert_eq!(
        r.poll_gpu(Some(
            "GPU device lost drawing Q3 revenue plan confidential.fig"
        )),
        Some(Outcome::Written)
    );
    assert_eq!(
        r.poll_gpu(Some(
            "GPU device lost drawing Q3 revenue plan confidential.fig"
        )),
        None,
        "one loss, one report"
    );
    assert!(files(&r).contains(&"report-01.json".to_owned()));
    let b = r.bundle().expect("bundle");
    let v: Json = serde_json::from_str(&b.text).expect("json");
    assert_eq!(v["runs"][0]["run"], r.run_name());
    for secret in ["Q3", "revenue", "confidential", ".fig"] {
        assert!(!b.text.contains(secret), "{secret} in {}", b.text);
    }
    assert!(b.text.contains("device_lost"));
}

#[test]
fn two_recorders_started_at_once_get_runs_of_their_own_and_the_ticks_rise() {
    let tmp = Tmp::new();
    let a = Recorder::start(config(&tmp)).expect("start");
    let b = Recorder::start(config(&tmp)).expect("start");
    assert_ne!(a.run_name(), b.run_name());
    let (t1, t2) = (a.tick(), a.tick());
    assert!(t2 >= t1);
}

#[test]
fn a_directory_that_cannot_be_made_is_an_error_and_not_a_panic() {
    let tmp = Tmp::new();
    fs::create_dir_all(&tmp.0).expect("dir");
    fs::write(tmp.0.join("flight"), "a file where the directory should be").expect("file");
    let err = Recorder::start(config(&tmp)).expect_err("no directory");
    assert!(!err.to_string().contains("flight"), "{err}");
}

#[test]
fn the_default_directory_is_the_one_the_system_gives_for_state_and_a_variable_overrides_it() {
    let env = |pairs: &'static [(&'static str, &'static str)]| {
        move |k: &str| {
            pairs
                .iter()
                .find(|(n, _)| *n == k)
                .map(|(_, v)| (*v).to_owned())
        }
    };
    let p = |s: &str| Some(PathBuf::from(s));
    assert_eq!(
        default_dir_from("linux", &env(&[("HOME", "/home/p")])),
        p("/home/p/.local/state/meldframe/flight")
    );
    assert_eq!(
        default_dir_from(
            "linux",
            &env(&[("HOME", "/home/p"), ("XDG_STATE_HOME", "/x/state")])
        ),
        p("/x/state/meldframe/flight")
    );
    assert_eq!(
        default_dir_from(
            "linux",
            &env(&[("HOME", "/home/p"), ("XDG_STATE_HOME", "relative")])
        ),
        p("/home/p/.local/state/meldframe/flight"),
        "a relative XDG path is ignored, as the specification says"
    );
    assert_eq!(
        default_dir_from("macos", &env(&[("HOME", "/Users/p")])),
        p("/Users/p/Library/Logs/Meldframe/flight")
    );
    assert_eq!(
        default_dir_from(
            "windows",
            &env(&[("LOCALAPPDATA", "C:\\Users\\p\\AppData\\Local")])
        ),
        Some(
            PathBuf::from("C:\\Users\\p\\AppData\\Local")
                .join("Meldframe")
                .join("flight")
        )
    );
    assert_eq!(
        default_dir_from(
            "linux",
            &env(&[("HOME", "/home/p"), ("MELDFRAME_FLIGHT_DIR", "/tmp/mine")])
        ),
        p("/tmp/mine")
    );
    assert_eq!(
        default_dir_from(
            "linux",
            &env(&[("HOME", "/home/p"), ("MELDFRAME_FLIGHT_DIR", "")])
        ),
        p("/home/p/.local/state/meldframe/flight"),
        "an empty variable is not a directory"
    );
    assert_eq!(
        default_dir_from("linux", &env(&[])),
        None,
        "no home, no directory: the recorder is off, and says so"
    );
    assert_eq!(default_dir_from("linux", &env(&[("HOME", "")])), None);
    assert_eq!(
        default_dir_from("plan9", &env(&[("HOME", "/h")])),
        None,
        "a system we do not know"
    );
}

#[test]
fn the_registered_literal_of_the_shell_is_scrubbed_from_every_file() {
    let tmp = Tmp::new();
    let mut scrubber = Scrubber::new();
    scrubber.add_literal("dev-token-value-1234");
    let mut c = config(&tmp);
    c.scrubber = scrubber;
    let r = Recorder::start(c).expect("start");
    r.event(Event::new(1, Kind::Error).with(
        "why",
        Value::untrusted("sent dev-token-value-1234 to the server"),
    ));
    r.finish();
    let log = r.with_flight(|f| {
        String::from_utf8(f.store().read(f.run(), "events.jsonl").expect("log")).expect("utf8")
    });
    assert!(!log.contains("dev-token-value-1234"), "{log}");
}

#[test]
fn a_relative_directory_is_made_absolute_when_the_recorder_starts() {
    // The signal handler opens its file by path, long after the start, when the program may have changed its directory.
    let name = format!("meldframe-rel-flight-{}", std::process::id());
    let cwd = std::env::current_dir().expect("cwd");
    // Removed even when an assertion fails.
    struct Clean(PathBuf);
    impl Drop for Clean {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.0);
        }
    }
    let _clean = Clean(cwd.join(&name));
    let r = {
        let mut c = RecorderConfig::new(
            PathBuf::from(&name),
            BuildInfo::new("1.2.3", "abcdef0123456789", "x86_64-linux"),
        );
        c.install_hooks = false;
        Recorder::start(c).expect("start")
    };
    assert!(r.dir().is_absolute(), "{:?}", r.dir());
    assert_eq!(r.dir(), cwd.join(&name));
    assert!(cwd.join(&name).join(r.run_name()).is_dir());
}
