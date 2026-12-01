//! The size cap of a report and the count of reports an end record carries.

use meldframe_flight::limits::{MAX_REPORT_BYTES, REPORT_RECENT};
use meldframe_flight::report::{Payload, PayloadClass};
use meldframe_flight::{
    BuildInfo, Event, Flight, Kind, MemStore, ReportKind, RunId, Scrubber, Store, Value,
};
use serde_json::Value as Json;

fn flight() -> Flight<MemStore> {
    let build = BuildInfo::new("1.2.3", "abcdef0123456789", "aarch64-macos");
    Flight::start(
        MemStore::new(),
        RunId::from_start(1),
        build,
        Scrubber::new(),
        0,
    )
    .expect("start")
}

fn read(f: &Flight<MemStore>, name: &str) -> (usize, Json) {
    let bytes = f.store().read(f.run(), name).expect("read");
    (bytes.len(), serde_json::from_slice(&bytes).expect("json"))
}

/// An event whose `fields` fields each hold a text of 120 characters (the most a field keeps): about 150 bytes a field.
fn big_event(n: u64, fields: usize) -> Event {
    let text = format!("{n:04} {}", "lorem ipsum dolor ".repeat(8));
    (0..fields).fold(Event::new(n, Kind::Notice), |e, i| {
        let key = ["a", "b", "c", "d", "e", "f", "g", "h"][i];
        e.with(key, Value::untrusted(text.clone()))
    })
}

#[test]
fn a_report_that_would_pass_its_cap_carries_fewer_entries_by_halves_and_keeps_the_newest() {
    // Only a build for developers keeps the text, so only there the entries are as big as the ring holds them.
    let kind = ReportKind::Panic {
        payload: Payload::with_first_line(PayloadClass::Str, "boom"),
        location: None,
        thread: None,
    };
    // 64 entries of eight fields do not fit and 32 do not either; 64 of four fields do not fit and 32 do.
    for (fields, kept) in [(8, 16), (4, 32)] {
        let mut f = flight();
        for n in 1..=100 {
            f.event(big_event(n, fields)).expect("event");
        }
        let name = f.report(200, &kind).expect("report").expect("written");
        let (len, v) = read(&f, &name);
        let recent = v["recent"].as_array().expect("recent");
        assert!(len <= MAX_REPORT_BYTES, "{len} bytes");
        assert!(recent.len() < REPORT_RECENT, "{REPORT_RECENT} do not fit");
        assert_eq!(recent.len(), kept, "{fields} fields");
        assert_eq!(recent.last().expect("last")["kind"], "panic");
        assert_eq!(
            recent[recent.len() - 2]["fields"]["a"]["text"]
                .as_str()
                .expect("text")
                .get(..4),
            Some("0100"),
            "the newest entries are the ones kept"
        );
    }
}

#[test]
fn the_end_record_counts_the_reports_that_were_written() {
    let mut f = flight();
    f.finish(1).expect("finish");
    assert_eq!(read(&f, "end.json").1["reports"], 0);
    let mut f = flight();
    for n in 0..3 {
        f.report(n, &ReportKind::Signal { number: 6 })
            .expect("report");
    }
    f.finish(9).expect("finish");
    let (_, end) = read(&f, "end.json");
    assert_eq!(end["reports"], 3);
    assert_eq!(end["schema"], 1);
}
