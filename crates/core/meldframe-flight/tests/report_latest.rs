//! `Flight::report_latest`: the last slot of a run's reports belongs to the newest report, so a panic that comes after the
//! eight reports are used up (by panics that were caught) is not the one that has none.

use meldframe_flight::limits::MAX_REPORTS;
use meldframe_flight::{BuildInfo, Flight, MemStore, ReportKind, RunId, Scrubber, Store};
use serde_json::Value;

fn flight() -> Flight<MemStore> {
    let build = BuildInfo::new("1.2.3", "abcdef0123456789", "x86_64-linux");
    Flight::start(
        MemStore::new(),
        RunId::from_start(1),
        build,
        Scrubber::new(),
        0,
    )
    .expect("start")
}

fn report_files(f: &Flight<MemStore>) -> Vec<String> {
    f.store()
        .files(f.run())
        .expect("files")
        .into_iter()
        .map(|i| i.name)
        .filter(|n| n.starts_with("report-"))
        .collect()
}

fn tick_of(f: &Flight<MemStore>, name: &str) -> u64 {
    let v: Value =
        serde_json::from_slice(&f.store().read(f.run(), name).expect("read")).expect("json");
    v["tick"].as_u64().expect("tick")
}

#[test]
fn before_the_slots_are_used_up_it_is_the_same_as_report() {
    let mut f = flight();
    assert_eq!(
        f.report_latest(1, &ReportKind::Signal { number: 6 })
            .expect("report")
            .as_deref(),
        Some("report-01.json")
    );
    assert_eq!(
        f.report(2, &ReportKind::Signal { number: 6 })
            .expect("report")
            .as_deref(),
        Some("report-02.json")
    );
    assert_eq!(
        f.report_latest(3, &ReportKind::Signal { number: 6 })
            .expect("report")
            .as_deref(),
        Some("report-03.json")
    );
}

#[test]
fn after_the_eighth_it_replaces_the_last_slot_and_report_still_refuses() {
    let mut f = flight();
    for n in 1..=MAX_REPORTS as u64 {
        f.report(n, &ReportKind::Signal { number: 6 })
            .expect("report");
    }
    assert_eq!(
        f.report(50, &ReportKind::Signal { number: 6 })
            .expect("report"),
        None,
        "a plain report is capped"
    );
    assert_eq!(tick_of(&f, "report-08.json"), 8);
    for tick in [100, 101] {
        let name = f
            .report_latest(tick, &ReportKind::Signal { number: 11 })
            .expect("report");
        assert_eq!(name.as_deref(), Some("report-08.json"));
        assert_eq!(
            tick_of(&f, "report-08.json"),
            tick,
            "the newest is in the last slot"
        );
    }
    assert_eq!(report_files(&f).len(), MAX_REPORTS, "no ninth file");
    assert_eq!(tick_of(&f, "report-07.json"), 7, "the others are untouched");
    f.finish(200).expect("finish");
    let end: Value =
        serde_json::from_slice(&f.store().read(f.run(), "end.json").expect("end")).expect("json");
    assert_eq!(end["reports"], MAX_REPORTS);
}
