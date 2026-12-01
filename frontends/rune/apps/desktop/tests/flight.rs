//! The flight recorder in the real desktop binary: it is started, crashed on purpose in the three ways the acceptance of
//! E8.5.4 names, and asked for its support bundle. Each run is a child process of `meldframe-desktop` with a directory of its
//! own; the window is never opened (the crash comes before it, and the bundle command is not a window), so no display is
//! needed. What this does not prove is a crash inside Rune's event loop with a real window; see the epic's note.

use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Command, Output};
use std::sync::atomic::{AtomicU32, Ordering};

use serde_json::Value;

const BIN: &str = env!("CARGO_BIN_EXE_meldframe-desktop");
const TOKEN: &str = "mf_dev_0123456789abcdef0123456789abcdef";
const FORCE_TEXT: &str = "MELDFRAME_FLIGHT_FORCE_TEXT";
/// A token under 4 bytes, which the scrubber refuses to register.
const SHORT: &str = "q9z";
const DOCUMENT: &str = "Q3 revenue plan confidential.fig";

struct Tmp(PathBuf);

impl Tmp {
    fn new() -> Self {
        static N: AtomicU32 = AtomicU32::new(0);
        let dir = std::env::temp_dir().join(format!(
            "meldframe-desktop-flight-{}-{}",
            std::process::id(),
            N.fetch_add(1, Ordering::Relaxed)
        ));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).expect("dir");
        Tmp(dir)
    }

    fn flight(&self) -> PathBuf {
        self.0.join("flight")
    }
}

impl Drop for Tmp {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

/// The desktop binary with the recorder's directory in `dir`, a token in the environment and, when asked, a crash and the
/// text of the message it carries (a document name and the token: what a panic message could hold).
fn desktop(dir: &Path, force: Option<&str>) -> Command {
    let mut c = Command::new(BIN);
    c.env_clear()
        .env("MELDFRAME_FLIGHT_DIR", dir)
        .env("MELDFRAME_TOKEN", TOKEN)
        .env("MELDFRAME_SERVER", "http://127.0.0.1:9");
    if let Some(f) = force {
        c.env("MELDFRAME_FLIGHT_FORCE", f).env(
            "MELDFRAME_FLIGHT_FORCE_TEXT",
            format!("device lost drawing {DOCUMENT} and the token {TOKEN}"),
        );
    }
    c
}

fn run_dir(dir: &Path) -> PathBuf {
    let mut runs: Vec<PathBuf> = fs::read_dir(dir)
        .expect("root")
        .flatten()
        .map(|e| e.path())
        .filter(|p| p.is_dir())
        .collect();
    runs.sort();
    runs.pop().expect("a run")
}

fn read(dir: &Path, name: &str) -> (String, Value) {
    let text =
        fs::read_to_string(run_dir(dir).join(name)).unwrap_or_else(|e| panic!("{name}: {e}"));
    let json = serde_json::from_str(&text).expect("json");
    (text, json)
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

fn all_files_clean(dir: &Path) {
    for run in fs::read_dir(dir).expect("root").flatten() {
        for file in fs::read_dir(run.path()).expect("run").flatten() {
            let name = file.file_name().to_string_lossy().into_owned();
            if name.starts_with("report-") {
                assert_clean(&fs::read_to_string(file.path()).expect("report"));
            }
        }
    }
}

#[test]
fn a_forced_panic_leaves_a_report_with_no_token_and_no_document_text() {
    let tmp = Tmp::new();
    let out = desktop(&tmp.flight(), Some("panic")).output().expect("run");
    assert_eq!(out.status.code(), Some(101), "{out:?}");
    let (text, v) = read(&tmp.flight(), "report-01.json");
    assert_eq!(v["kind"], "panic");
    assert_eq!(v["detail"]["payload"]["class"], "string");
    assert!(
        v["detail"]["payload"]["len"].as_u64().expect("len") > 20,
        "the length of the message is there, not the message"
    );
    assert_eq!(
        v["build"]["platform"],
        format!("{}-{}", std::env::consts::ARCH, std::env::consts::OS)
    );
    assert_clean(&text);
    assert!(
        !run_dir(&tmp.flight()).join("end.json").exists(),
        "a run that crashed has no end record"
    );
}

#[cfg(unix)]
#[test]
fn a_forced_fatal_signal_leaves_a_report_and_the_process_dies_of_it() {
    use std::os::unix::process::ExitStatusExt;
    let tmp = Tmp::new();
    let out = desktop(&tmp.flight(), Some("signal"))
        .output()
        .expect("run");
    assert_eq!(out.status.signal(), Some(11), "{out:?}");
    let (text, v) = read(&tmp.flight(), "report-signal.json");
    assert_eq!(
        (v["kind"].as_str(), v["detail"]["name"].as_str()),
        (Some("signal"), Some("SIGSEGV"))
    );
    assert_clean(&text);
}

#[test]
fn a_forced_gpu_loss_leaves_a_report_with_our_word_and_not_the_message() {
    let tmp = Tmp::new();
    let out = desktop(&tmp.flight(), Some("gpu-lost"))
        .output()
        .expect("run");
    assert_eq!(out.status.code(), Some(0), "{out:?}");
    let (text, v) = read(&tmp.flight(), "report-01.json");
    assert_eq!(v["kind"], "gpu_lost");
    assert_eq!(v["detail"]["reason"], "device_lost");
    assert_clean(&text);
    assert!(
        run_dir(&tmp.flight()).join("end.json").exists(),
        "the run stopped on purpose"
    );
    let log = fs::read_to_string(run_dir(&tmp.flight()).join("events.jsonl")).expect("log");
    assert!(
        !log.contains(TOKEN),
        "the token the shell knew is gone from the log too: {log}"
    );
}

#[test]
fn the_support_bundle_command_writes_a_file_and_starts_no_run() {
    let tmp = Tmp::new();
    for force in ["panic", "gpu-lost"] {
        desktop(&tmp.flight(), Some(force)).output().expect("run");
    }
    #[cfg(unix)]
    desktop(&tmp.flight(), Some("signal"))
        .output()
        .expect("run");
    let runs_before = fs::read_dir(tmp.flight()).expect("root").count();
    let out_file = tmp.0.join("support.json");
    let out: Output = desktop(&tmp.flight(), None)
        .arg("--support-bundle")
        .arg(&out_file)
        .output()
        .expect("run");
    assert_eq!(out.status.code(), Some(0), "{out:?}");
    assert_eq!(
        fs::read_dir(tmp.flight()).expect("root").count(),
        runs_before,
        "the command starts no run"
    );
    let text = fs::read_to_string(&out_file).expect("the bundle");
    let v: Value = serde_json::from_str(&text).expect("json");
    assert_eq!(v["kind"], "support_bundle");
    assert!(v["runs"].as_array().expect("runs").len() >= 2);
    assert_clean(&text);
    let said = String::from_utf8_lossy(&out.stdout);
    assert!(
        said.contains("support.json") && !said.contains(TOKEN),
        "{said}"
    );
    all_files_clean(&tmp.flight());
    // A second time with the same name is refused and the first file is not touched.
    let again = desktop(&tmp.flight(), None)
        .arg("--support-bundle")
        .arg(&out_file)
        .output()
        .expect("run");
    assert_eq!(again.status.code(), Some(1), "{again:?}");
    assert_eq!(fs::read_to_string(&out_file).expect("bundle"), text);
}

#[test]
fn the_support_bundle_command_without_a_directory_says_so_and_exits_with_an_error() {
    let out = Command::new(BIN)
        .env_clear()
        .arg("--support-bundle")
        .arg("/nonexistent-meldframe-dir/never-written.json")
        .output()
        .expect("run");
    assert_eq!(out.status.code(), Some(1), "{out:?}");
    assert!(
        String::from_utf8_lossy(&out.stderr).contains("no directory"),
        "{out:?}"
    );
    assert!(!Path::new("/nonexistent-meldframe-dir/never-written.json").exists());
}

#[test]
fn a_support_bundle_command_with_no_path_is_a_usage_error() {
    let tmp = Tmp::new();
    let out = desktop(&tmp.flight(), None)
        .arg("--support-bundle")
        .output()
        .expect("run");
    assert_eq!(out.status.code(), Some(2), "{out:?}");
}

#[test]
fn an_unknown_force_value_is_refused_and_does_not_crash_the_app() {
    let tmp = Tmp::new();
    let out = desktop(&tmp.flight(), Some("everything"))
        .output()
        .expect("run");
    assert_eq!(out.status.code(), Some(2), "{out:?}");
    assert!(String::from_utf8_lossy(&out.stderr).contains("MELDFRAME_FLIGHT_FORCE"));
}

#[test]
fn a_token_that_has_no_known_shape_is_removed_from_the_log_because_the_shell_registered_it() {
    let tmp = Tmp::new();
    let out = desktop(&tmp.flight(), Some("gpu-lost"))
        .env("MELDFRAME_TOKEN", "plain-words-only")
        .env(
            FORCE_TEXT,
            "device lost, sent plain-words-only to the server",
        )
        .output()
        .expect("run");
    assert_eq!(out.status.code(), Some(0), "{out:?}");
    let log = fs::read_to_string(run_dir(&tmp.flight()).join("events.jsonl")).expect("log");
    assert!(log.contains("gpu_detail"), "the detail is logged: {log}");
    assert!(!log.contains("plain-words-only"), "{log}");
}

#[test]
fn the_equals_form_of_the_bundle_command_works_and_a_form_that_is_not_known_is_refused() {
    let tmp = Tmp::new();
    desktop(&tmp.flight(), Some("gpu-lost"))
        .output()
        .expect("run");
    let out_file = tmp.0.join("equals.json");
    let out = desktop(&tmp.flight(), None)
        .arg(format!("--support-bundle={}", out_file.display()))
        .output()
        .expect("run");
    assert_eq!(out.status.code(), Some(0), "{out:?}");
    assert!(out_file.exists());
    for bad in [
        "--support-bundle=",
        "--support-bundles",
        "--support-bundle-file=x",
    ] {
        let out = desktop(&tmp.flight(), None).arg(bad).output().expect("run");
        assert_eq!(out.status.code(), Some(2), "{bad}: {out:?}");
        assert!(
            String::from_utf8_lossy(&out.stderr).contains("usage"),
            "{bad}"
        );
    }
}

#[test]
fn the_bundle_command_does_not_create_the_directory_of_a_recorder_that_never_ran() {
    let tmp = Tmp::new();
    let out_file = tmp.0.join("none.json");
    let out = desktop(&tmp.flight(), None)
        .arg("--support-bundle")
        .arg(&out_file)
        .output()
        .expect("run");
    assert_eq!(out.status.code(), Some(1), "{out:?}");
    assert!(!tmp.flight().exists(), "nothing was made");
    assert!(!out_file.exists());
    assert!(
        String::from_utf8_lossy(&out.stderr).contains("no recorded runs"),
        "{out:?}"
    );
}

#[test]
fn a_token_too_short_for_the_scrubber_is_said_and_not_silently_left_out() {
    let tmp = Tmp::new();
    let out_file = tmp.0.join("short.json");
    let out = desktop(&tmp.flight(), Some("gpu-lost"))
        .env("MELDFRAME_TOKEN", SHORT)
        .output()
        .expect("run");
    let said = String::from_utf8_lossy(&out.stderr);
    assert!(
        said.contains("token") && said.contains("not registered"),
        "{said}"
    );
    assert!(
        !said.contains(SHORT),
        "the warning does not print the token: {said}"
    );
    assert_eq!(out.status.code(), Some(0), "the app goes on: {out:?}");
    let bundle = desktop(&tmp.flight(), None)
        .env("MELDFRAME_TOKEN", SHORT)
        .arg("--support-bundle")
        .arg(&out_file)
        .output()
        .expect("run");
    let bundle_said = String::from_utf8_lossy(&bundle.stderr);
    assert!(bundle_said.contains("not registered"), "{bundle:?}");
    assert!(!bundle_said.contains(SHORT), "{bundle_said}");
    let ok = desktop(&tmp.flight(), Some("gpu-lost"))
        .output()
        .expect("run");
    assert!(
        !String::from_utf8_lossy(&ok.stderr).contains("not registered"),
        "a token of 16 bytes or more is registered"
    );
}

/// A window that cannot be made ends the run with an error event, not as if the person had closed it. Linux only: there the
/// test has no display, and on another system the binary would open a window.
#[cfg(target_os = "linux")]
#[test]
fn a_window_that_cannot_be_made_is_in_the_log_as_an_error_and_the_run_still_ends() {
    let tmp = Tmp::new();
    let out = desktop(&tmp.flight(), None).output().expect("run");
    assert_eq!(out.status.code(), Some(1), "no display: {out:?}");
    let log = fs::read_to_string(run_dir(&tmp.flight()).join("events.jsonl")).expect("log");
    let error = log
        .lines()
        .find(|l| l.contains("\"kind\":\"error\""))
        .unwrap_or_else(|| panic!("an error event in {log}"));
    assert!(error.contains("window_failed"), "{error}");
    assert!(run_dir(&tmp.flight()).join("end.json").exists());
    assert!(!log.contains(TOKEN));
    let bundle = tmp.0.join("failed.json");
    let b = desktop(&tmp.flight(), None)
        .arg("--support-bundle")
        .arg(&bundle)
        .output()
        .expect("run");
    assert_eq!(b.status.code(), Some(0), "{b:?}");
    let text = fs::read_to_string(&bundle).expect("bundle");
    assert!(
        !text.contains("DISPLAY"),
        "the error text is not in the bundle: {text}"
    );
}

#[test]
fn a_window_failure_that_names_the_gpu_is_a_report_and_one_that_names_the_display_is_not() {
    use meldframe_flight::{BuildInfo, Store};
    use meldframe_flight_os::{Recorder, RecorderConfig};
    let tmp = Tmp::new();
    let mut config = RecorderConfig::new(
        tmp.flight(),
        BuildInfo::new("1.2.3", "abcdef0123456789", "x86_64-linux"),
    );
    config.install_hooks = false;
    let recorder = Recorder::start(config).expect("start");
    meldframe_desktop::flight::window_failed(
        &recorder,
        "neither WAYLAND_DISPLAY nor DISPLAY is set",
    );
    let reports = |r: &Recorder| {
        r.with_flight(|f| {
            f.store()
                .files(f.run())
                .expect("files")
                .into_iter()
                .filter(|i| i.name.starts_with("report-"))
                .count()
        })
    };
    assert_eq!(
        reports(&recorder),
        0,
        "a display error is an event of the log and no GPU report"
    );
    meldframe_desktop::flight::window_failed(&recorder, "the input device was removed");
    assert_eq!(
        reports(&recorder),
        0,
        "an unrelated device error is no GPU report"
    );
    meldframe_desktop::flight::window_failed(&recorder, "no GPU adapter or device found");
    assert_eq!(reports(&recorder), 1);
    let text = recorder.with_flight(|f| {
        String::from_utf8(f.store().read(f.run(), "report-01.json").expect("report")).expect("utf8")
    });
    assert!(text.contains("\"reason\":\"init_failed\""), "{text}");
}
