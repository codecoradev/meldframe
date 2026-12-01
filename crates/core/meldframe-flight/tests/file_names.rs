//! The names a run's files may have: nothing that a system reserves for something else.

use meldframe_flight::{check_file_name, valid_file_name};

#[test]
fn the_names_windows_reserves_are_refused_with_or_without_an_extension() {
    for name in [
        "con",
        "prn",
        "aux",
        "nul",
        "com1",
        "com9",
        "lpt1",
        "lpt9",
        "con.json",
        "nul.txt",
        "aux.jsonl",
        "com3.json",
    ] {
        assert!(!valid_file_name(name), "{name}");
        assert!(check_file_name(name).is_err(), "{name}");
    }
}

#[test]
fn names_that_only_look_like_them_and_the_names_of_the_recorder_are_kept() {
    for name in [
        "console.json",
        "null.json",
        "com0.json",
        "com10.json",
        "lpt0",
        "auxiliary",
        "report-01.json",
        "report-signal.json",
        "meta.json",
        "end.json",
        "events.jsonl",
        "con-1.json",
        "xcon.json",
    ] {
        assert!(valid_file_name(name), "{name}");
    }
}
