//! The panic hook: a report through the recorder, then the hook that was there before.

use std::panic::PanicHookInfo;

use meldframe_flight::report::{Payload, PayloadClass};
use meldframe_flight::{Location, ReportKind};

use crate::recorder::Recorder;

/// What the hook keeps of the message of a panic.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum PanicText {
    /// The class and the length of the message, and nothing of the text (the default: a message can hold the content of
    /// a file, which the scrubber cannot know).
    #[default]
    Hidden,
    /// The first line too, scrubbed and cut to 120 characters. For a build whose users know this; a release does not.
    FirstLine,
}

/// [`install_panic_hook_with`] with the message hidden.
pub fn install_panic_hook(recorder: Recorder) {
    install_panic_hook_with(recorder, PanicText::Hidden);
}

/// Sets a panic hook that writes a [`ReportKind::Panic`] report and then calls the hook that was set before (the
/// default one prints the message, so the console keeps working). It never waits for the recorder's lock: a panic
/// inside the recorder gets no report rather than a hang. The hook is global to the process.
pub fn install_panic_hook_with(recorder: Recorder, text: PanicText) {
    let previous = std::panic::take_hook();
    std::panic::set_hook(Box::new(move |info| {
        recorder.try_report(&panic_report(info, text));
        previous(info);
    }));
}

fn panic_report(info: &PanicHookInfo<'_>, keep: PanicText) -> ReportKind {
    let payload = info.payload();
    let (class, text) = if let Some(s) = payload.downcast_ref::<&str>() {
        (PayloadClass::Str, *s)
    } else if let Some(s) = payload.downcast_ref::<String>() {
        (PayloadClass::String, s.as_str())
    } else {
        (PayloadClass::Other, "")
    };
    let payload = match keep {
        PanicText::Hidden => Payload::hidden(class, text),
        PanicText::FirstLine => Payload::with_first_line(class, text),
    };
    ReportKind::Panic {
        payload,
        location: info.location().map(|l| Location {
            file: l.file().to_owned(),
            line: l.line(),
            column: l.column(),
        }),
        thread: std::thread::current().name().map(str::to_owned),
    }
}
