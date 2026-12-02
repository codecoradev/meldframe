//! The panic hook for real: a child process installs it, panics in the ways a program does, and the test reads what
//! the child left on disk. A hook is process-wide and a double panic aborts the process, so none of this runs here.

use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Command, Output};
use std::sync::atomic::{AtomicU32, Ordering};

use serde_json::Value;

const PROBE: &str = env!("CARGO_BIN_EXE_meldframe-flight-probe");
const TOKEN: &str = "mf_dev_0123456789abcdef0123456789abcdef";

struct Tmp(PathBuf);

impl Tmp {
    fn new() -> Self {
        static N: AtomicU32 = AtomicU32::new(0);
        let dir = std::env::temp_dir().join(format!(
            "meldframe-probe-{}-{}",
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

fn probe(dir: &Path, mode: &str) -> Output {
    Command::new(PROBE)
        .arg(dir)
        .arg(mode)
        .output()
        .expect("run the probe")
}

/// The reports of the one run the probe wrote, as text and as JSON.
fn reports(dir: &Path) -> Vec<(String, Value)> {
    let run = fs::read_dir(dir)
        .expect("root")
        .flatten()
        .next()
        .expect("a run")
        .path();
    let mut names: Vec<_> = fs::read_dir(run)
        .expect("run")
        .flatten()
        .map(|e| e.path())
        .filter(|p| {
            p.file_name()
                .is_some_and(|n| n.to_string_lossy().starts_with("report-"))
        })
        .collect();
    names.sort();
    names
        .iter()
        .map(|p| {
            let text = fs::read_to_string(p).expect("report");
            let json = serde_json::from_str(&text).expect("json");
            (text, json)
        })
        .collect()
}

fn assert_clean(text: &str) {
    for secret in [
        TOKEN,
        "0123456789abcdef",
        "Q3",
        "revenue",
        "confidential",
        ".fig",
    ] {
        assert!(!text.contains(secret), "{secret} in {text}");
    }
}

#[test]
fn a_panic_on_the_main_thread_leaves_a_report_and_the_previous_hook_still_runs() {
    let tmp = Tmp::new();
    let out = probe(&tmp.0, "panic-main");
    assert_eq!(
        out.status.code(),
        Some(101),
        "the process dies as a panic does"
    );
    let stderr = String::from_utf8_lossy(&out.stderr);
    assert!(
        stderr.contains("previous hook ran"),
        "the hook before ours was called: {stderr}"
    );
    let r = reports(&tmp.0);
    assert_eq!(r.len(), 1);
    let (text, v) = &r[0];
    assert_eq!(v["kind"], "panic");
    assert_eq!(v["detail"]["payload"]["class"], "string");
    assert_eq!(v["detail"]["thread"], "main");
    let file = v["detail"]["location"]["file"].as_str().expect("file");
    assert!(file.ends_with("src/bin/probe.rs"), "{file}");
    assert!(
        !file.contains("/root") && !file.starts_with('/'),
        "no directory above the crate: {file}"
    );
    assert!(v["detail"]["payload"].get("firstLine").is_none());
    assert_clean(text);
}

#[test]
fn a_build_for_developers_keeps_a_scrubbed_first_line() {
    let tmp = Tmp::new();
    probe(&tmp.0, "panic-main-dev");
    let (text, v) = &reports(&tmp.0)[0];
    let line = v["detail"]["payload"]["firstLine"]
        .as_str()
        .expect("first line");
    assert!(line.contains("failed to open"), "{line}");
    assert!(
        !text.contains("0123456789abcdef"),
        "the token is scrubbed from the line: {text}"
    );
}

#[test]
fn a_panic_in_a_spawned_thread_leaves_a_report_and_the_program_goes_on() {
    let tmp = Tmp::new();
    let out = probe(&tmp.0, "panic-thread");
    assert_eq!(
        out.status.code(),
        Some(0),
        "the join saw the panic and the program finished: {out:?}"
    );
    let r = reports(&tmp.0);
    assert_eq!(r.len(), 1);
    assert_eq!(
        r[0].1["detail"]["thread"], "other",
        "the name of the thread is not kept"
    );
    assert_clean(&r[0].0);
}

#[test]
fn a_panic_while_the_panicking_thread_holds_the_flight_lock_does_not_hang_or_report() {
    let tmp = Tmp::new();
    let out = probe(&tmp.0, "panic-locked");
    assert_eq!(
        out.status.code(),
        Some(0),
        "the probe finished, so the hook did not wait: {out:?}"
    );
    assert!(String::from_utf8_lossy(&out.stderr).contains("previous hook ran"));
    let run = fs::read_dir(&tmp.0)
        .expect("root")
        .flatten()
        .next()
        .expect("a run")
        .path();
    let any = fs::read_dir(run)
        .expect("run")
        .flatten()
        .any(|e| e.file_name().to_string_lossy().starts_with("report-"));
    assert!(
        !any,
        "the lock was held, so there is no report, and that is said in the docs"
    );
}

#[cfg(unix)]
#[test]
fn a_double_panic_reports_both_and_then_aborts_as_the_runtime_does() {
    use std::os::unix::process::ExitStatusExt;
    let tmp = Tmp::new();
    let out = probe(&tmp.0, "double-panic");
    assert_eq!(
        out.status.signal(),
        Some(6),
        "the runtime aborts on a panic in a drop during unwinding: {out:?}"
    );
    let r = reports(&tmp.0);
    // Two panics, and, on a runtime that reports it, the "panic in a destructor during cleanup" it raises before it aborts.
    assert!(
        (2..=3).contains(&r.len()),
        "a report for each panic the runtime reports: {}",
        r.len()
    );
    for (text, v) in &r {
        assert_eq!(v["kind"], "panic");
        assert_clean(text);
    }
}

#[test]
fn a_panic_after_the_reports_are_used_up_is_capped_and_still_exits() {
    let tmp = Tmp::new();
    let out = probe(&tmp.0, "panic-many");
    assert_eq!(out.status.code(), Some(0), "{out:?}");
    assert_eq!(
        reports(&tmp.0).len(),
        8,
        "a run writes at most eight reports"
    );
    let (text, _) = &reports(&tmp.0)[7];
    assert!(
        text.contains("\"tick\":21"),
        "the twelfth panic, the newest, is in the last slot: {text}"
    );
}
