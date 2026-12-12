//! The three variables: what they accept, and that a bad value names the variable.

use meldframe_http_observe::{Format, parse_format, parse_level, parse_listen};
use tracing::level_filters::LevelFilter;

#[test]
fn the_level_defaults_to_info_and_takes_the_six_names_in_any_case() {
    assert_eq!(parse_level(None), Ok(LevelFilter::INFO));
    for (text, level) in [
        ("off", LevelFilter::OFF),
        ("ERROR", LevelFilter::ERROR),
        (" Warn ", LevelFilter::WARN),
        ("info", LevelFilter::INFO),
        ("debug", LevelFilter::DEBUG),
        ("trace", LevelFilter::TRACE),
    ] {
        assert_eq!(parse_level(Some(text)), Ok(level), "{text:?}");
    }
}

#[test]
fn nonsense_for_the_level_is_refused_and_names_the_variable() {
    for text in [
        "",
        "  ",
        "loud",
        "3",
        "meldframe=trace",
        "info,hyper=trace",
        "warning",
    ] {
        let error = parse_level(Some(text)).unwrap_err();
        assert!(error.contains("MELDFRAME_LOG"), "{text:?}: {error}");
        assert!(!error.contains("MELDFRAME_LOG_FORMAT"), "{error}");
    }
}

#[test]
fn the_format_defaults_to_text_and_refuses_the_rest() {
    assert_eq!(parse_format(None), Ok(Format::Text));
    assert_eq!(parse_format(Some(" JSON ")), Ok(Format::Json));
    for text in ["", "xml", "pretty"] {
        let error = parse_format(Some(text)).unwrap_err();
        assert!(error.contains("MELDFRAME_LOG_FORMAT"), "{text:?}: {error}");
    }
}

#[test]
fn the_counters_are_off_unless_an_address_is_set_and_it_must_be_loopback() {
    assert_eq!(parse_listen(None), Ok(None));
    assert_eq!(
        parse_listen(Some(" 127.0.0.1:9100 ")),
        Ok(Some("127.0.0.1:9100".parse().unwrap()))
    );
    assert_eq!(
        parse_listen(Some("[::1]:0")),
        Ok(Some("[::1]:0".parse().unwrap()))
    );
    for text in [
        "",
        "9100",
        "localhost:9100",
        "0.0.0.0:9100",
        "[::]:9100",
        "10.0.0.5:9100",
        "192.168.1.2:9100",
        "example.com:9100",
        "127.0.0.1",
    ] {
        let error = parse_listen(Some(text)).unwrap_err();
        assert!(
            error.contains("MELDFRAME_METRICS_LISTEN"),
            "{text:?}: {error}"
        );
    }
}
