//! The recorder handle: the secrets it takes and what it does with a folder that is not as it expects.

mod common;

use meldframe_flight::{BuildInfo, Store};
use meldframe_flight_os::{FsStore, Recorder};

fn build() -> BuildInfo {
    BuildInfo::new("0.0.0", "abcdef0123456789", "x86_64-linux")
}

#[test]
fn a_secret_that_cannot_be_kept_is_an_error_that_does_not_show_it_and_starts_nothing() {
    let too_many: Vec<String> = (0..65).map(|n| format!("secret-{n:03}")).collect();
    let many: Vec<&str> = too_many.iter().map(String::as_str).collect();
    let long = "x".repeat(257);
    for (label, secrets) in [
        ("short", vec!["abc"]),
        ("empty", vec![""]),
        ("long", vec![long.as_str()]),
        ("second", vec!["fine-secret", "no"]),
        ("many", many),
    ] {
        let dir = common::folder(&format!("literal-{label}"));
        let err = Recorder::start(&dir, build(), &secrets)
            .expect_err(label)
            .to_string();
        assert!(err.contains("is refused"), "{label}: {err}");
        assert!(
            !err.contains("fine-secret") && !err.contains("secret-0"),
            "{err}"
        );
        assert!(
            FsStore::open(&dir)
                .expect("open")
                .runs()
                .expect("runs")
                .is_empty(),
            "{label}: nothing started"
        );
    }
    let dir = common::folder("literal-edges");
    Recorder::start(&dir, build(), &["abcd", &"y".repeat(256)]).expect("4 and 256 bytes are kept");
}

#[test]
fn a_run_folder_that_is_a_stray_file_or_a_link_does_not_stop_a_start() {
    let dir = common::folder("start-strays");
    std::fs::write(dir.join("run-00000000000000000001"), b"not a folder").expect("file");
    std::fs::create_dir(dir.join("run-00000000000000000002")).expect("old run");
    std::fs::create_dir_all(
        dir.join("run-00000000000000000002")
            .join("stray")
            .join("deeper"),
    )
    .expect("stray");
    let rec = Recorder::start(&dir, build(), &[]).expect("start");
    assert_eq!(rec.root(), dir);
}
