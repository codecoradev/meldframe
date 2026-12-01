//! The report of a lost GPU: a word of ours for the reason, never the driver's message, and one report for one loss.

use std::sync::{Arc, Mutex};

use meldframe_flight::limits::MAX_TEXT;
use meldframe_flight::{BuildInfo, Flight, MemStore, RunId, Scrubber, Store};
use meldframe_flight_os::{GpuLossWatch, GpuReason, Outcome, report_gpu_lost};
use serde_json::Value;

const TOKEN: &str = "mf_dev_0123456789abcdef0123456789abcdef";

fn flight() -> Arc<Mutex<Flight<MemStore>>> {
    let build = BuildInfo::new("1.2.3", "abcdef0123456789", "aarch64-macos");
    let f = Flight::start(
        MemStore::new(),
        RunId::from_start(1),
        build,
        Scrubber::new(),
        0,
    )
    .expect("start");
    Arc::new(Mutex::new(f))
}

fn file(f: &Arc<Mutex<Flight<MemStore>>>, name: &str) -> String {
    let g = f.lock().expect("lock");
    String::from_utf8(g.store().read(g.run(), name).expect("read")).expect("utf8")
}

fn report_names(f: &Arc<Mutex<Flight<MemStore>>>) -> Vec<String> {
    let g = f.lock().expect("lock");
    g.store()
        .files(g.run())
        .expect("files")
        .into_iter()
        .map(|i| i.name)
        .filter(|n| n.starts_with("report-"))
        .collect()
}

fn hostile() -> String {
    format!(
        "GPU device lost while drawing Q3 revenue plan confidential.fig, Authorization: Bearer {TOKEN}"
    )
}

#[test]
fn a_driver_message_is_sorted_into_a_word_of_ours_and_never_kept() {
    for (message, want, label) in [
        (
            "the GPU device was lost",
            GpuReason::DeviceLost,
            "device_lost",
        ),
        (
            "DeviceLost: driver reset",
            GpuReason::DeviceLost,
            "device_lost",
        ),
        (
            "Device was destroyed.",
            GpuReason::DeviceLost,
            "device_lost",
        ),
        (
            "D3D12 device removed: hung",
            GpuReason::DeviceRemoved,
            "device_removed",
        ),
        ("wgpu OutOfMemory", GpuReason::OutOfMemory, "out_of_memory"),
        ("out of memory", GpuReason::OutOfMemory, "out_of_memory"),
        (
            "Validation Error in queue.submit",
            GpuReason::Uncaptured,
            "uncaptured_error",
        ),
        ("Internal error", GpuReason::Uncaptured, "uncaptured_error"),
        (
            "surface configure refused",
            GpuReason::SurfaceFailed,
            "surface_failed",
        ),
        (
            "Surface is lost",
            GpuReason::SurfaceFailed,
            "surface_failed",
        ),
        (
            "SurfaceError::Lost",
            GpuReason::SurfaceFailed,
            "surface_failed",
        ),
        (
            "cannot open /lost+found/x",
            GpuReason::DeviceLost,
            "device_lost",
        ),
        (
            "no GPU adapter or device",
            GpuReason::InitFailed,
            "init_failed",
        ),
        ("no input device", GpuReason::Unknown, "unknown"),
        (
            "could not open the keyboard device",
            GpuReason::Unknown,
            "unknown",
        ),
        (
            "no graphics device found",
            GpuReason::InitFailed,
            "init_failed",
        ),
        (
            "wgpu: request_device failed",
            GpuReason::InitFailed,
            "init_failed",
        ),
        ("something else entirely", GpuReason::Unknown, "unknown"),
        ("", GpuReason::Unknown, "unknown"),
    ] {
        let got = GpuReason::classify(message);
        assert_eq!(got, want, "{message:?}");
        assert_eq!(got.label(), label);
    }
    assert_eq!(
        GpuReason::classify(&"x".repeat(5_000_000)),
        GpuReason::Unknown,
        "a huge message is read in part and does not hang"
    );
    let late = format!("{} device lost", "x".repeat(2_000));
    assert_eq!(
        GpuReason::classify(&late),
        GpuReason::Unknown,
        "only the first 1,024 bytes are read"
    );
    assert_eq!(
        GpuReason::classify("caf\u{e9} device lost").label(),
        "device_lost"
    );
    let cut = format!("{}\u{e9}lost", "x".repeat(1_023));
    assert_eq!(
        GpuReason::classify(&cut),
        GpuReason::Unknown,
        "a cut inside a character is not a panic"
    );
}

#[test]
fn the_report_has_our_word_and_no_trace_of_the_message() {
    let f = flight();
    let message = hostile();
    assert_eq!(
        report_gpu_lost(&f, 9, GpuReason::classify(&message), &message),
        Outcome::Written
    );
    let text = file(&f, "report-01.json");
    let v: Value = serde_json::from_str(&text).expect("json");
    assert_eq!(v["kind"], "gpu_lost");
    assert_eq!(v["detail"], serde_json::json!({"reason": "device_lost"}));
    assert_eq!(v["tick"], 9);
    for secret in [
        TOKEN,
        "0123456789abcdef",
        "Q3",
        "revenue",
        "confidential",
        ".fig",
        "Bearer",
        "drawing",
    ] {
        assert!(!text.contains(secret), "{secret} in {text}");
    }
}

#[test]
fn the_log_keeps_only_a_scrubbed_and_cut_detail() {
    let f = flight();
    let message = format!("{} {}", hostile(), "y".repeat(10_000));
    report_gpu_lost(&f, 9, GpuReason::DeviceLost, &message);
    let log = file(&f, "events.jsonl");
    assert!(
        !log.contains(TOKEN) && !log.contains("0123456789abcdef"),
        "{log}"
    );
    let line = log
        .lines()
        .find(|l| l.contains("gpu_detail"))
        .expect("a notice with the detail");
    let v: Value = serde_json::from_str(line).expect("json");
    assert!(
        v["fields"]["gpu_detail"]["text"]
            .as_str()
            .expect("text")
            .chars()
            .count()
            <= MAX_TEXT
    );
}

#[test]
fn a_loss_is_reported_once_until_the_error_clears() {
    let f = flight();
    let mut watch = GpuLossWatch::new();
    assert_eq!(watch.poll(&f, 1, None), None, "no error, nothing to report");
    assert_eq!(
        watch.poll(&f, 2, Some("device lost")),
        Some(Outcome::Written)
    );
    assert_eq!(
        watch.poll(&f, 3, Some("device lost")),
        None,
        "the same loss, still latched"
    );
    assert_eq!(
        watch.poll(&f, 4, Some("a different message")),
        None,
        "a latch never changes its first reason"
    );
    assert_eq!(report_names(&f), ["report-01.json"]);
    assert_eq!(watch.poll(&f, 5, None), None, "the window came back");
    assert_eq!(
        watch.poll(&f, 6, Some("out of memory")),
        Some(Outcome::Written),
        "a later loss is a new one"
    );
    assert_eq!(report_names(&f), ["report-01.json", "report-02.json"]);
    assert_eq!(
        serde_json::from_str::<Value>(&file(&f, "report-02.json")).expect("json")["detail"]["reason"],
        "out_of_memory"
    );
}

#[test]
fn a_run_that_has_its_reports_is_capped_and_the_watch_says_so() {
    let f = flight();
    let mut watch = GpuLossWatch::new();
    for n in 0..8 {
        assert_eq!(watch.poll(&f, n * 2, Some("lost")), Some(Outcome::Written));
        watch.poll(&f, n * 2 + 1, None);
    }
    assert_eq!(watch.poll(&f, 99, Some("lost")), Some(Outcome::Capped));
}

#[test]
fn only_a_message_that_names_the_gpu_is_taken_for_one() {
    for (message, gpu) in [
        ("no GPU adapter found", true),
        ("the wgpu surface was lost", true),
        ("Vulkan: ERROR_DEVICE_LOST", true),
        ("Metal command buffer failed", true),
        ("DX12 device removed", true),
        ("no graphics device found", true),
        ("neither WAYLAND_DISPLAY nor DISPLAY is set", false),
        ("the input device was removed", false),
        ("the audio device is lost", false),
        ("could not open the keyboard device", false),
        ("", false),
    ] {
        assert_eq!(GpuReason::mentions_gpu(message), gpu, "{message:?}");
    }
    assert!(
        !GpuReason::mentions_gpu(&format!("{} gpu", "x".repeat(2_000))),
        "only the first 1,024 bytes are read"
    );
}
