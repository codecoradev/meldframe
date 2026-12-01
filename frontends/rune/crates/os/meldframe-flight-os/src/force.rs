//! A crash on purpose, for the tests of the shell: the switch that proves the recorder with the real binary.

use crate::{Outcome, Recorder};

/// Which crash to force.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ForceKind {
    /// A panic whose message is the text given.
    Panic,
    /// A segmentation fault (a panic where this system has no signal handler).
    Signal,
    /// A lost GPU whose driver message is the text given.
    GpuLost,
}

impl ForceKind {
    /// `panic`, `signal` or `gpu-lost`.
    pub fn parse(value: &str) -> Option<Self> {
        match value {
            "panic" => Some(ForceKind::Panic),
            "signal" => Some(ForceKind::Signal),
            "gpu-lost" => Some(ForceKind::GpuLost),
            _ => None,
        }
    }
}

impl Recorder {
    /// Forces the crash `kind`. `text` is what the crash carries, a message that holds whatever a message can (a document
    /// name, a token), so that a test can look for it in the reports: the recorder must hide it. A panic and a signal do not
    /// return; a lost GPU returns what became of its report.
    pub fn force(&self, kind: ForceKind, text: &str) -> Option<Outcome> {
        match kind {
            ForceKind::Panic => panic!("{text}"),
            ForceKind::Signal => {
                #[cfg(unix)]
                crate::signal_sys::raise_segv();
                #[cfg(not(unix))]
                panic!("forced signal: no handler on this system");
                #[allow(unreachable_code)]
                None
            }
            ForceKind::GpuLost => self.poll_gpu(Some(text)),
        }
    }
}
