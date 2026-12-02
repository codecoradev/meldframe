//! The report of a lost GPU: our own word for the reason, never the driver's message, and once for one loss.
//!
//! What Rune offers (the revision this workspace pins, `rune-gpu` and `rune`): a window's GPU failure policy
//! (`App::gpu_loss_policy`: `Recover` by default, which retries and falls back to a software adapter without telling the
//! app, or `Terminal`, which latches the first failure for good and stops the window), and `AppHandle::window_error()`,
//! which answers `Some(message)` while a window could not be made or a `Terminal` window has latched. The kind of failure
//! (`GpuFailureKind`, `fallback::Failure`) is not public, and the message is a driver's text, up to 512 bytes of it, which
//! may name anything. So the seam is a message in and a word out: the shell polls `window_error` and gives the text to
//! [`GpuLossWatch::poll`], which sorts it into a [`GpuReason`] by keywords ([`GpuReason::classify`]) and writes a
//! `gpu_lost` report that holds the word only. The message goes to the log as a scrubbed, cut `Untrusted` field
//! (`gpu_detail`), which the log has always allowed and a report never carries.

use std::sync::{Mutex, PoisonError};

use meldframe_flight::{Event, Flight, Kind, ReportKind, Store, Value};

use crate::Outcome;

/// The most of a driver's message that is read to sort it, in bytes.
const READ_BYTES: usize = 1024;

/// Why the GPU was lost, as a word of ours. A closed list: the report holds `label` and nothing else about the loss.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum GpuReason {
    /// The device was lost: a driver reset, a timeout, the device destroyed under the app.
    DeviceLost,
    /// The system removed the device (Direct3D's device removed).
    DeviceRemoved,
    /// The GPU ran out of memory.
    OutOfMemory,
    /// A validation or internal error the app did not catch.
    Uncaptured,
    /// The window's surface could not be made or configured again.
    SurfaceFailed,
    /// There was no adapter or device to start with.
    InitFailed,
    /// A message none of the words above fits.
    Unknown,
}

impl GpuReason {
    /// The word written in the report: a static label of ours.
    pub fn label(self) -> &'static str {
        match self {
            GpuReason::DeviceLost => "device_lost",
            GpuReason::DeviceRemoved => "device_removed",
            GpuReason::OutOfMemory => "out_of_memory",
            GpuReason::Uncaptured => "uncaptured_error",
            GpuReason::SurfaceFailed => "surface_failed",
            GpuReason::InitFailed => "init_failed",
            GpuReason::Unknown => "unknown",
        }
    }

    /// True when the message names the GPU: `gpu`, `adapter`, `graphics device`, `wgpu`, `vulkan`, `metal`, `dx12` or `d3d`,
    /// in the first [`READ_BYTES`] bytes and without regard to case. A message about the display, an input device or the
    /// audio is not one, and is not given to the watch of the lost GPU. A guess, like [`GpuReason::classify`].
    pub fn mentions_gpu(message: &str) -> bool {
        let text = head(message).to_ascii_lowercase();
        [
            "gpu",
            "adapter",
            "graphics device",
            "wgpu",
            "vulkan",
            "metal",
            "dx12",
            "d3d",
        ]
        .iter()
        .any(|w| text.contains(w))
    }

    /// Sorts a driver's message by keywords, in the first [`READ_BYTES`] bytes and without regard to case. A guess:
    /// the message is not ours and its words change with the driver, so a message that fits none is `Unknown`. The text
    /// is read and dropped; none of it reaches the result.
    pub fn classify(message: &str) -> GpuReason {
        let text = head(message).to_ascii_lowercase();
        let has = |words: &[&str]| words.iter().any(|w| text.contains(w));
        if has(&["out of memory", "outofmemory", "out_of_memory"]) {
            GpuReason::OutOfMemory
        } else if has(&["removed"]) {
            GpuReason::DeviceRemoved
        } else if has(&["surface"]) {
            // Before `lost`: "surface is lost" is the surface, and the most specific word comes first.
            GpuReason::SurfaceFailed
        } else if has(&["lost", "destroyed"]) {
            GpuReason::DeviceLost
        } else if has(&["validation", "internal", "uncaptured"]) {
            GpuReason::Uncaptured
        } else if has(&["adapter", "gpu", "graphics device", "request_device"]) {
            GpuReason::InitFailed
        } else {
            GpuReason::Unknown
        }
    }
}

/// The first [`READ_BYTES`] bytes of `message`, cut on a character boundary.
fn head(message: &str) -> &str {
    let mut end = message.len().min(READ_BYTES);
    while !message.is_char_boundary(end) {
        end -= 1;
    }
    &message[..end]
}

/// Writes the report of a lost GPU: the log gets `detail` as a scrubbed and cut field of a notice, and the report gets
/// `reason` and nothing of `detail`. It takes the recorder's lock and waits for it (a watcher thread is not a panic hook).
pub fn report_gpu_lost<S: Store>(
    flight: &Mutex<Flight<S>>,
    tick: u64,
    reason: GpuReason,
    detail: &str,
) -> Outcome {
    let mut guard = flight.lock().unwrap_or_else(PoisonError::into_inner);
    let notice = Event::new(tick, Kind::Notice).with("gpu_detail", Value::untrusted(detail));
    let _ = guard.event(notice);
    match guard.report(
        tick,
        &ReportKind::GpuLost {
            reason: reason.label(),
        },
    ) {
        Ok(Some(_)) => Outcome::Written,
        Ok(None) => Outcome::Capped,
        Err(_) => Outcome::Failed,
    }
}

/// Turns the answers of `window_error` into one report for each loss. The shell calls [`GpuLossWatch::poll`] now and then
/// (a thread, or the frame tick); the same error asked again is the same loss, and an answer of `None` ends it, so a window
/// that came back and failed again is reported again (up to the 8 reports of a run).
#[derive(Debug, Default)]
pub struct GpuLossWatch {
    latched: bool,
}

impl GpuLossWatch {
    pub fn new() -> Self {
        Self::default()
    }

    /// `error` is what `window_error` answers now. Returns what became of a report when this call wrote one.
    pub fn poll<S: Store>(
        &mut self,
        flight: &Mutex<Flight<S>>,
        tick: u64,
        error: Option<&str>,
    ) -> Option<Outcome> {
        match error {
            Some(message) if !self.latched => {
                self.latched = true;
                Some(report_gpu_lost(
                    flight,
                    tick,
                    GpuReason::classify(message),
                    message,
                ))
            }
            Some(_) => None,
            None => {
                self.latched = false;
                None
            }
        }
    }
}
