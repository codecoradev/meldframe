//! The panic hook, in a process of its own (the hook is global): a forced panic in a thread leaves a report, and the
//! hook that was there before still runs.

mod common;

use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};

use meldframe_flight::BuildInfo;
use meldframe_flight_os::{Recorder, install_panic_hook};

#[test]
fn a_forced_panic_leaves_a_report_with_no_token_and_no_message_and_the_previous_hook_runs() {
    let dir = common::folder("hook");
    let calls = Arc::new(AtomicUsize::new(0));
    let seen = Arc::clone(&calls);
    std::panic::set_hook(Box::new(move |_| {
        seen.fetch_add(1, Ordering::SeqCst);
    }));
    let build = BuildInfo::new("1.2.3", "abcdef0123456789", "x86_64-linux");
    let rec = Recorder::start(&dir, build, &["hunter2hunter2"]).expect("start");
    install_panic_hook(rec.clone());

    let worker = std::thread::Builder::new()
        .name("worker-7".into())
        .spawn(|| {
            let url = format!(
                "https://u:pw@h.example/v1/live/f?token={}",
                common::DEV_TOKEN
            );
            panic!(
                "connect failed: {url} Authorization: Bearer abc123SECRET99 note=hunter2hunter2"
            );
        })
        .expect("spawn");
    assert!(worker.join().is_err());
    assert_eq!(
        calls.load(Ordering::SeqCst),
        1,
        "the previous hook ran once"
    );

    let run = common::the_run(&dir);
    let text = std::fs::read_to_string(run.join("report-01.json")).expect("a report");
    let v: serde_json::Value = serde_json::from_str(&text).expect("json");
    assert_eq!(v["kind"], "panic");
    assert_eq!(v["detail"]["thread"], "worker-7");
    assert_eq!(v["detail"]["payload"]["class"], "string");
    assert!(v["detail"]["payload"]["len"].as_u64().expect("len") > 40);
    assert!(
        v["detail"]["payload"].get("firstLine").is_none(),
        "the message is not kept by default"
    );
    assert!(!text.contains("connect failed"), "{text}");
    assert!(
        v["detail"]["location"]["file"]
            .as_str()
            .expect("file")
            .ends_with("hook.rs")
    );
    assert_eq!(v["build"]["version"], "1.2.3");
    for secret in [
        common::DEV_TOKEN,
        "abc123SECRET99",
        "hunter2hunter2",
        "u:pw",
    ] {
        assert!(!text.contains(secret), "{secret} in {text}");
    }
    for (path, body) in common::all_text(&dir) {
        assert!(
            !body.contains("abc123SECRET99") && !body.contains("0123456789abcdef0123456789abcdef"),
            "{path:?}"
        );
    }

    // A second panic is a second report; a panic with a payload that is not text still reports.
    assert!(
        std::thread::spawn(|| std::panic::panic_any(42u8))
            .join()
            .is_err()
    );
    let second = std::fs::read_to_string(run.join("report-02.json")).expect("a second report");
    assert!(second.contains("\"class\":\"other\""));
    assert_eq!(calls.load(Ordering::SeqCst), 2);
}
