//! The fatal-signal handler, in child processes: each one installs it, starts a crash, and the test reads the report
//! the handler wrote and checks how the process died. Linux and macOS share the Unix code; only Linux is run here.

#![cfg(unix)]

use std::fs;
use std::os::unix::process::ExitStatusExt;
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
            "meldframe-sig-{}-{}",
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

fn run_dir(dir: &Path) -> PathBuf {
    fs::read_dir(dir)
        .expect("root")
        .flatten()
        .find(|e| e.file_name().to_string_lossy().starts_with("run-"))
        .expect("a run")
        .path()
}

fn report(dir: &Path) -> (String, Value) {
    let text =
        fs::read_to_string(run_dir(dir).join("report-signal.json")).expect("the handler's report");
    let json = serde_json::from_str(&text).expect("a report that parses");
    (text, json)
}

/// The signals the handler covers, by the name the probe takes and the number on this system.
fn signals() -> [(&'static str, i32, &'static str); 5] {
    [
        ("SEGV", libc::SIGSEGV, "SIGSEGV"),
        ("BUS", libc::SIGBUS, "SIGBUS"),
        ("ILL", libc::SIGILL, "SIGILL"),
        ("FPE", libc::SIGFPE, "SIGFPE"),
        ("ABRT", libc::SIGABRT, "SIGABRT"),
    ]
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
fn each_fatal_signal_leaves_a_report_and_the_process_still_dies_of_that_signal() {
    for (mode, number, name) in signals() {
        let tmp = Tmp::new();
        let out = probe(&tmp.0, &format!("signal-{mode}"));
        assert_eq!(
            out.status.signal(),
            Some(number),
            "{name}: the process dies as it would have: {out:?}"
        );
        let (text, v) = report(&tmp.0);
        assert_eq!(v["schema"], 1);
        assert_eq!(v["kind"], "signal", "{name}");
        assert_eq!(v["detail"]["number"], number, "{name}");
        assert_eq!(v["detail"]["name"], name);
        assert_eq!(
            v["build"],
            serde_json::json!({"version": "1.2.3", "build": "abcdef0123456789", "platform": "x86_64-linux"})
        );
        assert_eq!(v["run"], "run-00000000000000000001");
        assert_eq!(v["tick"], 42, "the last tick the program noted");
        assert_clean(&text);
        let names: Vec<String> = fs::read_dir(run_dir(&tmp.0))
            .expect("run")
            .flatten()
            .map(|e| e.file_name().to_string_lossy().into_owned())
            .collect();
        assert!(
            !names.iter().any(|n| n.ends_with(".part")),
            "no half-written file is left: {names:?}"
        );
        let mode = fs::metadata(run_dir(&tmp.0).join("report-signal.json")).expect("meta");
        assert_eq!(
            std::os::unix::fs::PermissionsExt::mode(&mode.permissions()) & 0o777,
            0o600
        );
    }
}

#[test]
fn a_real_null_write_is_reported_as_a_segmentation_fault() {
    let tmp = Tmp::new();
    let out = probe(&tmp.0, "real-segv");
    assert_eq!(out.status.signal(), Some(libc::SIGSEGV), "{out:?}");
    assert_eq!(report(&tmp.0).1["detail"]["name"], "SIGSEGV");
}

#[test]
fn a_stack_overflow_in_a_thread_is_reported_from_the_alternate_stack() {
    let tmp = Tmp::new();
    let out = probe(&tmp.0, "overflow-thread");
    assert_eq!(out.status.signal(), Some(libc::SIGSEGV), "{out:?}");
    assert_eq!(report(&tmp.0).1["detail"]["name"], "SIGSEGV");
}

#[test]
fn a_stack_overflow_on_the_main_thread_is_reported_too() {
    let tmp = Tmp::new();
    let out = probe(&tmp.0, "overflow-main");
    assert_eq!(out.status.signal(), Some(libc::SIGSEGV), "{out:?}");
    assert_eq!(report(&tmp.0).1["detail"]["name"], "SIGSEGV");
}

#[test]
fn two_threads_that_fault_together_leave_one_report_and_one_death() {
    let tmp = Tmp::new();
    let out = probe(&tmp.0, "signal-two-threads");
    assert!(out.status.signal().is_some(), "{out:?}");
    let (text, v) = report(&tmp.0);
    assert_eq!(v["kind"], "signal");
    assert_clean(&text);
}

#[test]
fn a_second_install_is_refused_and_a_missing_run_directory_loses_the_report_without_hanging() {
    let tmp = Tmp::new();
    let out = probe(&tmp.0, "install-twice");
    assert_eq!(out.status.code(), Some(0), "{out:?}");
    assert!(
        String::from_utf8_lossy(&out.stdout).contains("second install: Err(AlreadyInstalled)"),
        "{out:?}"
    );
    let tmp = Tmp::new();
    let out = probe(&tmp.0, "signal-no-dir");
    assert_eq!(
        out.status.signal(),
        Some(libc::SIGSEGV),
        "the handler found no directory and still let the process die: {out:?}"
    );
}

#[test]
fn the_handler_does_not_write_through_a_link_left_where_it_writes() {
    let tmp = Tmp::new();
    let out = probe(&tmp.0, "signal-part-link");
    assert_eq!(out.status.signal(), Some(libc::SIGSEGV), "{out:?}");
    assert_eq!(
        fs::read_to_string(tmp.0.join("outside.txt")).expect("outside"),
        "keep"
    );
    assert!(!run_dir(&tmp.0).join("report-signal.json").exists());
}

/// The probe, killed and failed if it has not ended in 15 seconds: a handler that hangs must not hang the test.
fn probe_in_time(dir: &Path, mode: &str) -> std::process::ExitStatus {
    let mut child = Command::new(PROBE)
        .arg(dir)
        .arg(mode)
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::null())
        .spawn()
        .expect("run the probe");
    let start = std::time::Instant::now();
    loop {
        if let Some(status) = child.try_wait().expect("wait") {
            return status;
        }
        if start.elapsed() > std::time::Duration::from_secs(15) {
            let _ = child.kill();
            let _ = child.wait();
            panic!("{mode}: the process was still alive after 15 seconds: the handler hangs");
        }
        std::thread::sleep(std::time::Duration::from_millis(20));
    }
}

#[test]
fn a_report_that_could_not_be_written_whole_is_not_left_under_the_final_name() {
    let tmp = Tmp::new();
    let status = probe_in_time(&tmp.0, "signal-fsize");
    assert_eq!(
        status.signal(),
        Some(libc::SIGSEGV),
        "the process still dies of the signal"
    );
    let dir = run_dir(&tmp.0);
    assert!(
        !dir.join("report-signal.json").exists(),
        "an empty or half report under the final name is worse than none"
    );
    assert!(
        !dir.join("report-signal.json.part").exists(),
        "and the half file is removed"
    );
}

#[test]
fn a_named_pipe_where_the_handler_writes_does_not_hang_it() {
    for mode in ["signal-fifo", "signal-fifo-reader"] {
        let tmp = Tmp::new();
        let status = probe_in_time(&tmp.0, mode);
        assert_eq!(
            status.signal(),
            Some(libc::SIGSEGV),
            "{mode}: the process dies of the signal"
        );
        let dir = run_dir(&tmp.0);
        assert!(
            !dir.join("report-signal.json").exists(),
            "{mode}: no report"
        );
        assert!(
            !dir.join("report-signal.json.part").exists(),
            "{mode}: the pipe is removed, not renamed"
        );
    }
}

#[test]
fn the_probe_without_the_handler_leaves_no_signal_report() {
    let tmp = Tmp::new();
    let out = probe(&tmp.0, "unhandled-segv");
    assert_eq!(out.status.signal(), Some(libc::SIGSEGV), "{out:?}");
    assert!(!run_dir(&tmp.0).join("report-signal.json").exists());
}
