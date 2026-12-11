//! The three variables of this crate, parsed once at start. A bad value is an error that names the variable, as every
//! other setting of the server (docs/operations.md); an unset one keeps its default.

use std::net::SocketAddr;
use tracing::level_filters::LevelFilter;

/// The variable that sets the least important event written: `off`, `error`, `warn`, `info` (the default), `debug` or
/// `trace`, in any case.
pub const LOG: &str = "MELDFRAME_LOG";
/// The variable that sets the shape of a line: `text` (the default) or `json`.
pub const LOG_FORMAT: &str = "MELDFRAME_LOG_FORMAT";
/// The variable that turns the counters on: a loopback address and a port. Unset, there is no listener.
pub const METRICS_LISTEN: &str = "MELDFRAME_METRICS_LISTEN";

/// How much is written. A request that was answered with a server error is a warning, any other request is `info`.
pub type Level = LevelFilter;

/// The shape of a line.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Format {
    /// `2026-12-11T10:00:00.123456Z  INFO meldframe::access: request method=GET route=/v1/health status=200 ...`
    #[default]
    Text,
    /// One JSON object for each line, the fields as members of `fields`.
    Json,
}

impl Format {
    /// The word an operator writes, for the line printed at start.
    pub fn as_str(self) -> &'static str {
        match self {
            Format::Text => "text",
            Format::Json => "json",
        }
    }
}

/// The level in `raw` (the variable's text, `None` when unset). Whitespace around it is trimmed. An empty value is an
/// error, as for every limit: a template that leaves the variable empty is a mistake to show.
pub fn parse_level(raw: Option<&str>) -> Result<Level, String> {
    let Some(raw) = raw else {
        return Ok(LevelFilter::INFO);
    };
    match raw.trim().to_ascii_lowercase().as_str() {
        "" => Err(format!("{LOG} is set but empty; unset it to use info")),
        "off" => Ok(LevelFilter::OFF),
        "error" => Ok(LevelFilter::ERROR),
        "warn" => Ok(LevelFilter::WARN),
        "info" => Ok(LevelFilter::INFO),
        "debug" => Ok(LevelFilter::DEBUG),
        "trace" => Ok(LevelFilter::TRACE),
        other => Err(format!(
            "{LOG}: {other:?} is not a level (use off, error, warn, info, debug or trace)"
        )),
    }
}

/// The format in `raw`.
pub fn parse_format(raw: Option<&str>) -> Result<Format, String> {
    let Some(raw) = raw else {
        return Ok(Format::Text);
    };
    match raw.trim().to_ascii_lowercase().as_str() {
        "" => Err(format!(
            "{LOG_FORMAT} is set but empty; unset it to use text"
        )),
        "text" => Ok(Format::Text),
        "json" => Ok(Format::Json),
        other => Err(format!(
            "{LOG_FORMAT}: {other:?} is not a format (use text or json)"
        )),
    }
}

/// The address of the counters' listener in `raw`, or `None` when unset. It must be a loopback address with a port
/// (`127.0.0.1:9100`, `[::1]:9100`; port 0 takes one the system picks and the server prints it): the counters have no
/// credential, so they are not served to a network. A host name is refused (it could resolve to anything), and so is an
/// address that is not loopback; to reach the counters from another machine, scrape through an agent on this one.
pub fn parse_listen(raw: Option<&str>) -> Result<Option<SocketAddr>, String> {
    let Some(raw) = raw else {
        return Ok(None);
    };
    let text = raw.trim();
    if text.is_empty() {
        return Err(format!(
            "{METRICS_LISTEN} is set but empty; unset it to serve no counters"
        ));
    }
    let addr: SocketAddr = text.parse().map_err(|_| {
        format!("{METRICS_LISTEN}: {text:?} is not an address and a port, such as 127.0.0.1:9100")
    })?;
    if !addr.ip().is_loopback() {
        return Err(format!(
            "{METRICS_LISTEN}: {addr} is not a loopback address; the counters have no credential, so they are served on 127.0.0.1 or ::1 only"
        ));
    }
    Ok(Some(addr))
}
