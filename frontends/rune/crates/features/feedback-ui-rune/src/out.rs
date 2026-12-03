//! What a control of this crate asks of the host: a request and nothing more, because none of them is a rule of the app layer.

use std::rc::Rc;

/// What a press asks for. The host answers each: `Retry` is `Action::Reconnect` with the host's clock, `Reload` loads the file again
/// (a fresh snapshot and `Action::Reload`, or a new start of the window) and `DismissToast` is `ToastUi::dismiss`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Out {
    Retry,
    Reload,
    DismissToast,
}

/// How a view hands a request to the host, over the host's state `S`.
pub type Send<S> = Rc<dyn Fn(&mut S, Out)>;
