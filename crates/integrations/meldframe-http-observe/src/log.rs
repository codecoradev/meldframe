//! The subscriber that writes the log: one layer, to a writer, in the shape the operator chose, showing only the events
//! of this crate's own target (`meldframe`) at or above the level.

use crate::settings::{Format, Level};
use std::io;
use std::sync::{Arc, Mutex};
use tracing::Subscriber;
use tracing_subscriber::fmt::{self, MakeWriter};
use tracing_subscriber::{Layer, Registry, filter::Targets, layer::SubscriberExt};

/// The target of every event the server writes. The filter below lets this one through and nothing else.
pub const TARGET: &str = "meldframe";

/// The subscriber for `level` and `format` that writes to `writer`. Events of any target outside [`TARGET`] (hyper's,
/// sqlx's, rustls') are dropped before they are formatted, so a library that logs more than it should (a statement, a
/// header name) cannot reach the output, whatever the level.
pub fn subscriber<W>(level: Level, format: Format, writer: W) -> impl Subscriber + Send + Sync
where
    W: for<'a> MakeWriter<'a> + Send + Sync + 'static,
{
    let layer: Box<dyn Layer<Registry> + Send + Sync> = match format {
        Format::Text => fmt::layer().with_ansi(false).with_writer(writer).boxed(),
        Format::Json => fmt::layer()
            .json()
            .with_ansi(false)
            .with_current_span(false)
            .with_span_list(false)
            .with_writer(writer)
            .boxed(),
    };
    Registry::default().with(layer.with_filter(Targets::new().with_target(TARGET, level)))
}

/// Installs the subscriber for the process, writing to the standard error (the standard output carries the lines the
/// start prints and the tests read). An error is a subscriber that was already installed.
pub fn install(level: Level, format: Format) -> Result<(), String> {
    tracing::subscriber::set_global_default(subscriber(level, format, io::stderr))
        .map_err(|e| format!("the log could not be installed: {e}"))
}

/// A writer that keeps what is written to it, for a test that reads the log.
#[derive(Debug, Clone, Default)]
pub struct Capture(Arc<Mutex<Vec<u8>>>);

impl Capture {
    pub fn new() -> Self {
        Self::default()
    }

    /// Everything written so far, as text.
    pub fn text(&self) -> String {
        let bytes = self.0.lock().unwrap_or_else(|p| p.into_inner());
        String::from_utf8_lossy(&bytes).into_owned()
    }
}

impl io::Write for Capture {
    fn write(&mut self, buf: &[u8]) -> io::Result<usize> {
        self.0
            .lock()
            .unwrap_or_else(|p| p.into_inner())
            .extend_from_slice(buf);
        Ok(buf.len())
    }

    fn flush(&mut self) -> io::Result<()> {
        Ok(())
    }
}

impl<'a> MakeWriter<'a> for Capture {
    type Writer = Capture;

    fn make_writer(&'a self) -> Capture {
        self.clone()
    }
}
