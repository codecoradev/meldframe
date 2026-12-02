//! One run: fields made safe, the caps at their boundaries, the retention rule, the ring.

use meldframe_flight::limits::*;
use meldframe_flight::{
    BuildInfo, Event, Flight, Kind, MemStore, Metric, ReportKind, Ring, RunId, RunInfo, Sample,
    Scrubber, Store, Value, plan_retention, plan_retention_except, valid_file_name,
};
use serde_json::Value as Json;

fn build() -> BuildInfo {
    BuildInfo::new("0.0.0", "0123456789abcdef0123", "x86_64-linux")
}

fn start(store: MemStore, ms: u64) -> Flight<MemStore> {
    Flight::start(store, RunId::from_start(ms), build(), Scrubber::new(), 0).expect("start")
}

fn log<S: Store>(f: &Flight<S>) -> String {
    String::from_utf8(f.store().read(f.run(), "events.jsonl").expect("log")).expect("utf8")
}

fn lines(f: &Flight<MemStore>) -> Vec<Json> {
    log(f)
        .lines()
        .map(|l| serde_json::from_str(l).expect("a json line"))
        .collect()
}

#[test]
fn a_started_run_has_its_meta_and_a_start_event_and_no_end_until_it_stops() {
    let mut f = start(MemStore::new(), 1);
    let names = |f: &Flight<MemStore>| -> Vec<String> {
        f.store()
            .files(f.run())
            .expect("files")
            .into_iter()
            .map(|i| i.name)
            .collect()
    };
    assert_eq!(names(&f), ["events.jsonl", "meta.json"]);
    let meta: Json =
        serde_json::from_slice(&f.store().read(f.run(), "meta.json").expect("meta")).expect("json");
    assert_eq!(
        meta["build"]["build"], "0123456789abcdef",
        "a build id is cut to a short commit id"
    );
    f.finish(9).expect("finish");
    assert!(names(&f).contains(&"end.json".to_owned()));
    assert_eq!(lines(&f).last().expect("line")["kind"], "stop");
}

#[test]
fn text_fields_are_made_safe_scrubbed_and_capped() {
    let mut f = start(MemStore::new(), 1);
    let name_with_hidden = "Pay\u{202e}ment\u{200b} frame";
    let file_text = "Q3 revenue plan: ".to_owned() + &"lorem ipsum ".repeat(2_000);
    f.event(
        Event::new(1, Kind::Error)
            .with("name", Value::untrusted(name_with_hidden))
            .with("body", Value::untrusted(file_text))
            .with(
                "header",
                Value::untrusted("Authorization: Bearer abcdefgh12345"),
            )
            .with(
                "split",
                Value::untrusted(
                    "to\u{200b}ken=zzz99999 mf_dev_0123\u{202e}456789abcdef0123456789abcdef",
                ),
            ),
    )
    .expect("event");
    let line = &lines(&f)[1]["fields"];
    assert_eq!(line["name"]["text"], "Payment frame");
    assert!(line["body"]["text"].as_str().expect("text").chars().count() <= MAX_TEXT);
    let all = log(&f);
    for secret in ["abcdefgh12345", "zzz99999", "456789abcdef0123456789abcdef"] {
        assert!(!all.contains(secret), "{secret} in {all}");
    }
    assert!(!all.contains('\u{202e}') && !all.contains('\u{200b}'));
}

#[test]
fn an_identifier_that_is_not_plain_or_is_a_secret_becomes_a_marker() {
    let mut f = start(MemStore::new(), 1);
    f.event(
        Event::new(1, Kind::Action)
            .with("ok", Value::id("file_dev"))
            .with("spaced", Value::id("a node name"))
            .with("long", Value::id("x".repeat(MAX_ID + 1)))
            .with("edge", Value::id("y".repeat(MAX_ID)))
            .with(
                "token",
                Value::id("mf_dev_0123456789abcdef0123456789abcdef"),
            )
            .with("empty", Value::id("")),
    )
    .expect("event");
    let fields = &lines(&f)[1]["fields"];
    assert_eq!(fields["ok"], "file_dev");
    assert_eq!(fields["spaced"], "[id]");
    assert_eq!(fields["long"], "[id]");
    assert_eq!(fields["edge"], "y".repeat(MAX_ID));
    assert_eq!(fields["token"], "[id]");
    assert_eq!(fields["empty"], "[id]");
}

#[test]
fn typed_fields_keep_their_types_and_an_event_holds_at_most_eight() {
    let mut f = start(MemStore::new(), 1);
    let mut e = Event::new(7, Kind::Effect)
        .with("b", Value::Bool(true))
        .with("i", Value::Int(-3))
        .with("c", Value::Count(u64::MAX))
        .with("k", Value::Code("send_ops"));
    for _ in 0..10 {
        e = e.with("more", Value::Count(1));
    }
    assert_eq!(e.fields.len(), MAX_FIELDS);
    f.event(e).expect("event");
    let v = &lines(&f)[1];
    assert_eq!(
        (v["tick"].as_u64(), v["kind"].as_str()),
        (Some(7), Some("effect"))
    );
    assert_eq!(v["fields"]["i"], -3);
    assert_eq!(v["fields"]["c"], u64::MAX);
    assert_eq!(v["fields"]["b"], true);
}

#[test]
fn the_log_stops_at_its_line_cap_and_counts_what_it_did_not_write() {
    let mut f = start(MemStore::new(), 1);
    for n in 0..(MAX_LOG_LINES as u64 + 4) {
        f.event(Event::new(n, Kind::Frame)).expect("event");
    }
    assert_eq!(log(&f).lines().count(), MAX_LOG_LINES);
    assert_eq!(
        f.dropped(),
        5,
        "the start event took the first line, so the last five of the 10,004 did not fit"
    );
}

#[test]
fn the_log_stops_at_its_byte_cap_and_never_passes_it() {
    let mut f = start(MemStore::new(), 1);
    let fat = "w".repeat(MAX_TEXT * 4);
    for n in 0..2_000u64 {
        let mut e = Event::new(n, Kind::Notice);
        for key in ["a", "b", "c", "d", "e", "f", "g", "h"] {
            e = e.with(key, Value::untrusted(fat.as_str()));
        }
        f.event(e).expect("event");
    }
    let bytes = log(&f).len();
    assert!(bytes <= MAX_LOG_BYTES, "{bytes}");
    assert!(
        bytes + 1_100 > MAX_LOG_BYTES,
        "the log stopped early at {bytes}"
    );
    assert!(f.dropped() > 0);
}

#[test]
fn the_worst_event_fits_the_line_cap_so_nothing_is_cut_in_the_log() {
    // Eight fields of the widest characters, the most a text can take: the cap on a line is a guard that these never reach.
    let mut f = start(MemStore::new(), 1);
    let wide = "\u{10348}".repeat(MAX_TEXT * 2);
    let mut e = Event::new(u64::MAX, Kind::Notice);
    for key in [
        "field_a", "field_b", "field_c", "field_d", "field_e", "field_f", "field_g", "field_h",
    ] {
        e = e.with(key, Value::untrusted(wide.as_str()));
    }
    f.event(e).expect("event");
    assert_eq!(f.dropped(), 0);
    let longest = log(&f).lines().map(str::len).max().expect("lines");
    assert!(longest < MAX_LINE, "{longest}");
}

#[test]
fn samples_go_to_the_log_with_their_metric() {
    let mut f = start(MemStore::new(), 1);
    f.sample(Sample {
        tick: 5,
        metric: Metric::FrameUs,
        value: 1234,
    })
    .expect("sample");
    let v = &lines(&f)[1];
    assert_eq!(
        (v["t"].as_str(), v["metric"].as_str(), v["value"].as_u64()),
        (Some("sample"), Some("frame_us"), Some(1234))
    );
}

#[test]
fn the_ring_keeps_the_newest_within_its_entry_and_byte_caps() {
    let mut r = Ring::new(3, 100);
    for n in 0..5u32 {
        assert!(r.push(10, n));
    }
    assert_eq!(r.newest(10).copied().collect::<Vec<_>>(), [2, 3, 4]);
    assert_eq!(r.newest(2).copied().collect::<Vec<_>>(), [3, 4]);
    let mut r = Ring::new(10, 100);
    for n in 0..4u32 {
        r.push(40, n);
    }
    assert_eq!(
        (r.len(), r.bytes()),
        (2, 80),
        "a third of 40 bytes would pass 100"
    );
    assert!(r.push(100, 9), "an entry of exactly the cap is kept, alone");
    assert_eq!((r.len(), r.bytes()), (1, 100));
    assert!(!r.push(101, 10), "an entry over the cap is not kept");
    assert_eq!(r.len(), 1, "and does not empty the ring");
    assert!(!Ring::<u8>::new(0, 10).push(1, 1));
}

#[test]
fn a_report_holds_the_newest_entries_only_and_stays_under_its_cap() {
    let mut f = start(MemStore::new(), 1);
    for n in 0..(RING_ENTRIES as u64 + 40) {
        f.event(Event::new(n, Kind::Frame).with("n", Value::Count(n)))
            .expect("event");
    }
    let name = f
        .report(
            999,
            &ReportKind::GpuLost {
                reason: "device_lost",
            },
        )
        .expect("report")
        .expect("written");
    let text = f.store().read(f.run(), &name).expect("report");
    assert!(text.len() <= MAX_REPORT_BYTES);
    let v: Json = serde_json::from_slice(&text).expect("json");
    let recent = v["recent"].as_array().expect("recent");
    assert_eq!(recent.len(), REPORT_RECENT);
    assert_eq!(
        recent.last().expect("last")["kind"],
        "gpu_lost",
        "the report's own event is the newest"
    );
    assert_eq!(
        recent[recent.len() - 2]["fields"]["n"],
        RING_ENTRIES as u64 + 39
    );
}

#[test]
fn a_run_writes_at_most_eight_reports() {
    let mut f = start(MemStore::new(), 1);
    for n in 1..=MAX_REPORTS {
        let name = f
            .report(n as u64, &ReportKind::Signal { number: 11 })
            .expect("report");
        assert_eq!(
            name.as_deref(),
            Some(format!("report-{n:02}.json").as_str())
        );
    }
    assert_eq!(
        f.report(99, &ReportKind::Signal { number: 11 })
            .expect("report"),
        None
    );
    assert!(valid_file_name("report-08.json"));
}

fn run(ms: u64, bytes: u64) -> RunInfo {
    RunInfo {
        id: RunId::from_start(ms),
        bytes,
    }
}

#[test]
fn retention_by_number_deletes_the_oldest_so_that_the_new_run_makes_ten() {
    let nine: Vec<RunInfo> = (1..=9).map(|n| run(n, 10)).collect();
    assert!(
        plan_retention(&nine).is_empty(),
        "nine and the new one are ten"
    );
    let ten: Vec<RunInfo> = (1..=10).rev().map(|n| run(n, 10)).collect();
    assert_eq!(
        plan_retention(&ten),
        [RunId::from_start(1)],
        "given in any order, the oldest goes"
    );
    let twelve: Vec<RunInfo> = (1..=12).map(|n| run(n, 10)).collect();
    assert_eq!(
        plan_retention(&twelve),
        [
            RunId::from_start(1),
            RunId::from_start(2),
            RunId::from_start(3)
        ]
    );
}

#[test]
fn retention_by_size_leaves_room_for_a_whole_new_run() {
    let room = (MAX_TOTAL_BYTES - MAX_RUN_BYTES) as u64;
    assert!(
        plan_retention(&[run(1, room / 2), run(2, room - room / 2)]).is_empty(),
        "exactly full is allowed"
    );
    assert_eq!(
        plan_retention(&[run(1, room / 2), run(2, room - room / 2 + 1)]),
        [RunId::from_start(1)],
        "one byte over deletes the oldest"
    );
    let big = MAX_TOTAL_BYTES as u64;
    assert_eq!(
        plan_retention(&[run(1, big), run(2, big), run(3, 1)]),
        [RunId::from_start(1), RunId::from_start(2)]
    );
    assert!(plan_retention(&[]).is_empty());
}

#[test]
fn starting_a_run_applies_the_retention_rule_to_the_store() {
    let mut store = MemStore::new();
    for n in 1..=12 {
        store.create_run(&RunId::from_start(n)).expect("create");
        store
            .write(&RunId::from_start(n), "meta.json", b"{}")
            .expect("write");
    }
    let f = start(store, 100);
    let kept: Vec<String> = f
        .store()
        .runs()
        .expect("runs")
        .into_iter()
        .map(|r| r.id.as_str().to_owned())
        .collect();
    assert_eq!(kept.len(), MAX_RUNS);
    assert!(!kept.contains(&RunId::from_start(1).as_str().to_owned()));
    assert!(kept.contains(&RunId::from_start(100).as_str().to_owned()));
}

#[test]
fn a_run_name_and_a_file_name_are_checked_before_they_reach_a_disk() {
    assert_eq!(
        RunId::parse("run-00000000000000000007"),
        Some(RunId::from_start(7))
    );
    for bad in [
        "",
        "run-7",
        "run-0000000000000000000a",
        "../run-00000000000000000007",
        "run-000000000000000000070",
    ] {
        assert_eq!(RunId::parse(bad), None, "{bad}");
    }
    for ok in ["events.jsonl", "meta.json", "report-01.json"] {
        assert!(valid_file_name(ok), "{ok}");
    }
    for bad in [
        "",
        "..",
        ".x",
        "a/b",
        "a\\b",
        "A.json",
        "a.b.c",
        &"x".repeat(33),
    ] {
        assert!(!valid_file_name(bad), "{bad}");
    }
    let mut s = MemStore::new();
    s.create_run(&RunId::from_start(1)).expect("create");
    assert!(s.write(&RunId::from_start(1), "../evil", b"x").is_err());
    assert!(s.create_run(&RunId::from_start(1)).is_err());
}

/// A store that cannot delete some runs, as a disk that refuses does.
#[derive(Clone)]
struct Stubborn {
    inner: MemStore,
    refuses: Vec<RunId>,
}

impl Store for Stubborn {
    fn runs(&self) -> Result<Vec<RunInfo>, meldframe_flight::StoreError> {
        self.inner.runs()
    }
    fn create_run(&mut self, run: &RunId) -> Result<(), meldframe_flight::StoreError> {
        self.inner.create_run(run)
    }
    fn write(
        &mut self,
        run: &RunId,
        name: &str,
        data: &[u8],
    ) -> Result<(), meldframe_flight::StoreError> {
        self.inner.write(run, name, data)
    }
    fn append(
        &mut self,
        run: &RunId,
        name: &str,
        data: &[u8],
    ) -> Result<(), meldframe_flight::StoreError> {
        self.inner.append(run, name, data)
    }
    fn read(&self, run: &RunId, name: &str) -> Result<Vec<u8>, meldframe_flight::StoreError> {
        self.inner.read(run, name)
    }
    fn files(
        &self,
        run: &RunId,
    ) -> Result<Vec<meldframe_flight::FileInfo>, meldframe_flight::StoreError> {
        self.inner.files(run)
    }
    fn delete_run(&mut self, run: &RunId) -> Result<(), meldframe_flight::StoreError> {
        if self.refuses.contains(run) {
            return Err(meldframe_flight::StoreError("delete refused".into()));
        }
        self.inner.delete_run(run)
    }
}

fn stubborn(runs: u64, refuses: &[u64]) -> Stubborn {
    let mut inner = MemStore::new();
    for n in 1..=runs {
        inner.create_run(&RunId::from_start(n)).expect("create");
        inner
            .write(&RunId::from_start(n), "meta.json", b"{}")
            .expect("write");
    }
    Stubborn {
        inner,
        refuses: refuses.iter().map(|n| RunId::from_start(*n)).collect(),
    }
}

#[test]
fn a_run_that_cannot_be_deleted_stays_and_the_next_oldest_is_deleted_in_its_place() {
    let store = stubborn(12, &[1, 2]);
    let f = Flight::start(store, RunId::from_start(100), build(), Scrubber::new(), 0)
        .expect("start goes on");
    let mut ids: Vec<String> = f
        .store()
        .runs()
        .expect("runs")
        .into_iter()
        .map(|r| r.id.as_str().to_owned())
        .collect();
    ids.sort();
    let want: Vec<String> = [1, 2, 6, 7, 8, 9, 10, 11, 12, 100]
        .iter()
        .map(|n| RunId::from_start(*n).as_str().to_owned())
        .collect();
    assert_eq!(
        ids, want,
        "the two that stayed, the nine newest less three taken, and the new run: ten"
    );
    assert_eq!(f.stuck_runs(), 2);
    assert!(log(&f).contains("retention_stuck"), "a notice says so");
}

#[test]
fn when_every_old_run_is_stuck_the_run_still_starts() {
    let all: Vec<u64> = (1..=12).collect();
    let f = Flight::start(
        stubborn(12, &all),
        RunId::from_start(100),
        build(),
        Scrubber::new(),
        0,
    )
    .expect("start");
    assert_eq!(
        f.stuck_runs(),
        12,
        "every run it tried to delete stayed, and it tried each once"
    );
    assert_eq!(f.store().runs().expect("runs").len(), 13);
}

#[test]
fn the_plan_skips_the_runs_that_are_stuck_and_still_counts_them() {
    let runs: Vec<RunInfo> = (1..=11).map(|n| run(n, 10)).collect();
    let stuck = [RunId::from_start(1)];
    assert_eq!(
        plan_retention_except(&runs, &stuck),
        [RunId::from_start(2), RunId::from_start(3)]
    );
    assert_eq!(
        plan_retention(&runs),
        [RunId::from_start(1), RunId::from_start(2)]
    );
}
