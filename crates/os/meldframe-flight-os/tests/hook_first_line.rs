//! The panic hook with the first line kept (the choice of a build for developers), in a process of its own.

mod common;

use meldframe_flight::BuildInfo;
use meldframe_flight_os::{PanicText, Recorder, install_panic_hook_with};

#[test]
fn the_first_line_is_kept_scrubbed_and_cut_when_the_build_asks_for_it() {
    let dir = common::folder("hook-first-line");
    std::panic::set_hook(Box::new(|_| {}));
    let build = BuildInfo::new("1.2.3", "abcdef0123456789", "x86_64-linux");
    let rec = Recorder::start(&dir, build, &["hunter2hunter2"]).expect("start");
    install_panic_hook_with(rec, PanicText::FirstLine);
    let worker = std::thread::spawn(|| {
        let url = format!("https://u:pw@h.example/v1/f?token={}", common::DEV_TOKEN);
        panic!("connect failed: {url} note=hunter2hunter2\nsecond line is not kept");
    });
    assert!(worker.join().is_err());
    let text =
        std::fs::read_to_string(common::the_run(&dir).join("report-01.json")).expect("report");
    let v: serde_json::Value = serde_json::from_str(&text).expect("json");
    let line = v["detail"]["payload"]["firstLine"]
        .as_str()
        .expect("the first line");
    assert!(line.starts_with("connect failed: https://"), "{line}");
    for secret in [common::DEV_TOKEN, "hunter2hunter2", "u:pw", "second line"] {
        assert!(!text.contains(secret), "{secret} in {text}");
    }
    assert_eq!(PanicText::default(), PanicText::Hidden);
}
