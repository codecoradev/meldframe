//! The limits an operator may set at deploy time: each variable is parsed by one pure function with bounds, an unset
//! one keeps today's default, and a bad value is an error that names the variable (never a silent default).

use meldframe_server::settings::{
    DB_POOL, LIVE_MAX_STREAMS, LIVE_STREAMS_PER_FILE, Limit, MAX_CONNECTIONS,
    MAX_CONNECTIONS_PER_CLIENT, SHUTDOWN_SECS, Settings, WS_IDLE_SECS, parse_limit,
};
use meldframe_server::{LIVE_CONFIG, MAX_LIVE_STREAMS};
use std::collections::HashMap;

const ALL: [&Limit; 7] = [
    &MAX_CONNECTIONS,
    &MAX_CONNECTIONS_PER_CLIENT,
    &LIVE_MAX_STREAMS,
    &LIVE_STREAMS_PER_FILE,
    &DB_POOL,
    &WS_IDLE_SECS,
    &SHUTDOWN_SECS,
];

fn env(pairs: &[(&str, &str)]) -> impl Fn(&str) -> Option<String> {
    let map: HashMap<String, String> = pairs
        .iter()
        .map(|(k, v)| ((*k).to_owned(), (*v).to_owned()))
        .collect();
    move |name| map.get(name).cloned()
}

#[test]
fn nothing_set_keeps_the_defaults_this_server_always_had() {
    let s = Settings::from_lookup(env(&[])).unwrap();
    assert_eq!(s, Settings::default());
    assert_eq!(s.max_connections, 512);
    assert_eq!(s.max_connections_per_client, 32);
    assert_eq!(s.live_max_streams, MAX_LIVE_STREAMS);
    assert_eq!(s.live_max_streams, 1024);
    assert_eq!(s.live_streams_per_file, LIVE_CONFIG.max_streams);
    assert_eq!(s.live_streams_per_file, 64);
    assert_eq!(s.db_pool, 8);
    assert_eq!(s.ws_idle_secs, 120);
    assert_eq!(s.shutdown_secs, 10);
}

#[test]
fn every_variable_has_a_default_inside_its_own_bounds() {
    for l in ALL {
        assert!(l.min >= 1, "{}: the floor is at least 1", l.name);
        assert!(l.min <= l.default && l.default <= l.max, "{}", l.name);
        assert!(l.name.starts_with("MELDFRAME_"), "{}", l.name);
        assert_eq!(parse_limit(l, None), Ok(l.default), "{}", l.name);
    }
}

#[test]
fn a_valid_value_is_taken() {
    let s = Settings::from_lookup(env(&[
        ("MELDFRAME_MAX_CONNECTIONS", "2000"),
        ("MELDFRAME_MAX_CONNECTIONS_PER_CLIENT", "100"),
        ("MELDFRAME_LIVE_MAX_STREAMS", "1500"),
        ("MELDFRAME_LIVE_STREAMS_PER_FILE", "200"),
        ("MELDFRAME_DB_POOL", "20"),
        ("MELDFRAME_WS_IDLE_SECS", "300"),
        ("MELDFRAME_SHUTDOWN_SECS", "30"),
    ]))
    .unwrap();
    assert_eq!(
        (
            s.max_connections,
            s.max_connections_per_client,
            s.live_max_streams,
            s.live_streams_per_file,
            s.db_pool,
            s.ws_idle_secs,
            s.shutdown_secs
        ),
        (2000, 100, 1500, 200, 20, 300, 30)
    );
}

#[test]
fn the_floor_and_the_ceiling_are_inside_and_one_past_each_is_refused() {
    for l in ALL {
        assert_eq!(parse_limit(l, Some(&l.min.to_string())), Ok(l.min));
        assert_eq!(parse_limit(l, Some(&l.max.to_string())), Ok(l.max));
        assert!(parse_limit(l, Some(&(l.min - 1).to_string())).is_err());
        assert!(parse_limit(l, Some(&(l.max + 1).to_string())).is_err());
    }
}

#[test]
fn zero_is_refused_and_the_message_names_the_variable_and_the_bounds() {
    let e = parse_limit(&MAX_CONNECTIONS, Some("0")).unwrap_err();
    assert!(e.starts_with("MELDFRAME_MAX_CONNECTIONS"), "{e}");
    assert!(e.contains("between 1 and"), "{e}");
}

#[test]
fn a_value_over_the_ceiling_is_refused() {
    let e = parse_limit(&DB_POOL, Some("101")).unwrap_err();
    assert!(e.starts_with("MELDFRAME_DB_POOL"), "{e}");
    assert!(e.contains("101"), "{e}");
}

#[test]
fn an_empty_value_is_an_error_and_not_a_silent_default() {
    for blank in ["", " ", "\t\n"] {
        let e = parse_limit(&WS_IDLE_SECS, Some(blank)).unwrap_err();
        assert!(e.starts_with("MELDFRAME_WS_IDLE_SECS"), "{e}");
        assert!(e.contains("empty") && e.contains("unset"), "{e}");
    }
}

#[test]
fn whitespace_around_a_number_is_trimmed_and_inside_it_is_refused() {
    assert_eq!(parse_limit(&DB_POOL, Some(" 12 ")), Ok(12));
    assert_eq!(parse_limit(&DB_POOL, Some("\t12\n")), Ok(12));
    assert!(parse_limit(&DB_POOL, Some("1 2")).is_err());
}

#[test]
fn what_is_not_a_whole_number_is_refused() {
    for bad in [
        "abc",
        "-1",
        "+5",
        "1.5",
        "1e3",
        "0x10",
        "12a",
        "٣",
        "99999999999999999999999",
    ] {
        let e = parse_limit(&MAX_CONNECTIONS, Some(bad)).unwrap_err();
        assert!(e.starts_with("MELDFRAME_MAX_CONNECTIONS"), "{bad}: {e}");
    }
}

#[test]
fn a_bad_value_stops_the_whole_set_and_names_the_variable() {
    let e = Settings::from_lookup(env(&[
        ("MELDFRAME_MAX_CONNECTIONS", "100"),
        ("MELDFRAME_DB_POOL", "lots"),
    ]))
    .unwrap_err();
    assert!(e.starts_with("MELDFRAME_DB_POOL"), "{e}");
}

#[test]
fn a_per_client_cap_above_the_connection_cap_is_nonsense_and_is_refused() {
    let e = Settings::from_lookup(env(&[
        ("MELDFRAME_MAX_CONNECTIONS", "10"),
        ("MELDFRAME_MAX_CONNECTIONS_PER_CLIENT", "11"),
    ]))
    .unwrap_err();
    assert!(
        e.contains("MELDFRAME_MAX_CONNECTIONS_PER_CLIENT")
            && e.contains("MELDFRAME_MAX_CONNECTIONS"),
        "{e}"
    );
    // Equal is how a deployment behind one proxy turns the per-client cap off.
    let s = Settings::from_lookup(env(&[
        ("MELDFRAME_MAX_CONNECTIONS", "10"),
        ("MELDFRAME_MAX_CONNECTIONS_PER_CLIENT", "10"),
    ]))
    .unwrap();
    assert_eq!(s.max_connections_per_client, 10);
}

#[test]
fn the_default_per_client_cap_does_not_trip_a_small_connection_cap() {
    // Only the connection cap is set, below the default per-client cap of 32: the per-client cap follows it down.
    let s = Settings::from_lookup(env(&[("MELDFRAME_MAX_CONNECTIONS", "10")])).unwrap();
    assert_eq!(s.max_connections, 10);
    assert_eq!(s.max_connections_per_client, 10);
}

#[test]
fn streams_per_file_above_the_server_wide_cap_is_harmless_and_accepted() {
    let s = Settings::from_lookup(env(&[
        ("MELDFRAME_LIVE_MAX_STREAMS", "10"),
        ("MELDFRAME_LIVE_STREAMS_PER_FILE", "500"),
    ]))
    .unwrap();
    assert_eq!((s.live_max_streams, s.live_streams_per_file), (10, 500));
}

#[test]
fn the_live_config_changes_only_the_stream_cap_of_a_file() {
    let s = Settings::from_lookup(env(&[("MELDFRAME_LIVE_STREAMS_PER_FILE", "7")])).unwrap();
    let c = s.live_config();
    assert_eq!(c.max_streams, 7);
    let mut expected = LIVE_CONFIG;
    expected.max_streams = 7;
    assert_eq!(c, expected);
}

#[test]
fn the_summary_is_one_line_with_every_effective_value_and_no_secret() {
    let line = Settings::default().summary();
    assert!(!line.contains('\n'));
    for l in ALL {
        let name = l.name.strip_prefix("MELDFRAME_").unwrap().to_lowercase();
        assert!(
            line.contains(&format!("{name}={}", l.default)),
            "{name}: {line}"
        );
    }
    assert!(!line.to_lowercase().contains("token") && !line.contains("postgres://"));
}

#[test]
fn the_shutdown_time_is_1_to_120_seconds_and_10_by_default() {
    assert_eq!(
        (SHUTDOWN_SECS.default, SHUTDOWN_SECS.min, SHUTDOWN_SECS.max),
        (10, 1, 120)
    );
    assert!(parse_limit(&SHUTDOWN_SECS, Some("121")).is_err());
    assert!(parse_limit(&SHUTDOWN_SECS, Some("0")).is_err());
}

#[test]
fn the_log_and_the_counters_are_off_the_beaten_path_by_default() {
    let s = Settings::default();
    assert_eq!(s.log, meldframe_http_observe::Level::INFO);
    assert_eq!(s.log_format.as_str(), "text");
    assert_eq!(s.metrics_listen, None);
    let line = s.summary();
    for part in ["log=info", "log_format=text", "metrics=off"] {
        assert!(line.contains(part), "{part}: {line}");
    }
}

#[test]
fn the_log_variables_are_read_and_a_bad_one_names_itself() {
    let s = Settings::from_lookup(env(&[
        ("MELDFRAME_LOG", "debug"),
        ("MELDFRAME_LOG_FORMAT", "json"),
        ("MELDFRAME_METRICS_LISTEN", "127.0.0.1:9100"),
    ]))
    .unwrap();
    let line = s.summary();
    for part in ["log=debug", "log_format=json", "metrics=127.0.0.1:9100"] {
        assert!(line.contains(part), "{part}: {line}");
    }
    for (name, value) in [
        ("MELDFRAME_LOG", "loud"),
        ("MELDFRAME_LOG", ""),
        ("MELDFRAME_LOG_FORMAT", "xml"),
        ("MELDFRAME_METRICS_LISTEN", "0.0.0.0:9100"),
        ("MELDFRAME_METRICS_LISTEN", ""),
    ] {
        let error = Settings::from_lookup(env(&[(name, value)])).unwrap_err();
        assert!(error.contains(name), "{name}={value:?}: {error}");
    }
}
