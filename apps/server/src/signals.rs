//! The signals that end the server: the first one starts the shutdown, the second one leaves at once.

use meldframe_http::Shutdown;

/// Wait for a signal with `next`; on the first, call `on_first` and trigger `shutdown`; on the second, call `on_second`
/// (the caller ends the process there) and return. `next` is called twice, and a signal that arrives while the first
/// one is being handled counts as the second.
pub async fn drive(
    mut next: impl AsyncFnMut(),
    shutdown: Shutdown,
    on_first: impl FnOnce(),
    on_second: impl FnOnce(),
) {
    next().await;
    on_first();
    shutdown.trigger();
    next().await;
    on_second();
}

/// The signals of the operating system that ask a process to stop: SIGTERM (an orchestrator's stop) and SIGINT
/// (Ctrl-C), or Ctrl-C alone where there is no SIGTERM. Install it inside the runtime that will wait on it.
#[derive(Debug)]
pub struct Signals {
    #[cfg(unix)]
    term: tokio::signal::unix::Signal,
    #[cfg(unix)]
    int: tokio::signal::unix::Signal,
}

impl Signals {
    /// Register for the signals; they are held from here on, so one that arrives before the first [`Signals::next`]
    /// is not lost.
    pub fn install() -> std::io::Result<Self> {
        #[cfg(unix)]
        {
            use tokio::signal::unix::{SignalKind, signal};
            Ok(Signals {
                term: signal(SignalKind::terminate())?,
                int: signal(SignalKind::interrupt())?,
            })
        }
        #[cfg(not(unix))]
        {
            Ok(Signals {})
        }
    }

    /// Returns when one of the signals arrives.
    pub async fn next(&mut self) {
        #[cfg(unix)]
        tokio::select! {
            _ = self.term.recv() => {}
            _ = self.int.recv() => {}
        }
        #[cfg(not(unix))]
        let _ = tokio::signal::ctrl_c().await;
    }
}
