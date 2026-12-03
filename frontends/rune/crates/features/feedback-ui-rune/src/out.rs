//! What a control of this crate asks of the host: a request and nothing more, because none of them is a rule of the app layer.

use std::rc::Rc;

/// What a press asks for. The host answers each: `Retry` is `Action::Reconnect` with the host's clock, `Reload` loads the file again (a
/// fresh snapshot and `Action::Reload`, or a new start of the window), `AddFrame` is the palette's New frame entry for the Desktop
/// preset (`App::run_palette`, which centres the frame on the middle of the view), `DismissToast` is `ToastUi::dismiss` and `TryAgain`
/// starts the load that failed once more.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Out {
    Retry,
    Reload,
    AddFrame,
    DismissToast,
    TryAgain,
}

/// How a view hands a request to the host, over the host's state `S`.
pub type Send<S> = Rc<dyn Fn(&mut S, Out)>;
