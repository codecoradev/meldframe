//! The views as the functions a host calls, and the layer the editor lays over the canvas: the toast and the banners, in the order the
//! web copy draws them (a later one over an earlier one).

use crate::banner::{Banner, banners};
use crate::out::{Out, Send};
use crate::toast::{Toast, ToastUi};
use crate::{banner_view, toast_view};
use meldframe_app_model::AppState;
use meldframe_ui_rune::bound::Theme;
use rune::{El, el};
use std::rc::Rc;

/// What the layer over the canvas draws.
#[derive(Debug, Clone, Copy)]
pub struct Props<'a> {
    pub theme: Theme,
    /// The connection, the unconfirmed changes and the refusal of the client, all the app layer's.
    pub state: &'a AppState,
    /// Why the canvas could not start (the platform's reason, empty for none), or `None` while it did.
    pub canvas_error: Option<&'a str>,
    pub toast: &'a ToastUi,
}

/// The toast and the banners in one element that fills the window and takes no pointer but for what it draws.
pub fn layer<S: 'static>(props: Props<'_>, send: impl Fn(&mut S, Out) + 'static) -> El {
    let send: Send<S> = Rc::new(send);
    el().key("feedback")
        .pin(Some(0.0), Some(0.0), Some(0.0), Some(0.0))
        .child(toast_view::region(
            props.theme,
            props.toast.current(),
            &send,
        ))
        .child(banner_view::stack(
            props.theme,
            &banners(props.state, props.canvas_error),
            &send,
        ))
}

/// The banners alone, over the top of the canvas.
pub fn banner_stack<S: 'static>(
    theme: Theme,
    banners: &[Banner],
    send: impl Fn(&mut S, Out) + 'static,
) -> El {
    banner_view::stack(theme, banners, &(Rc::new(send) as Send<S>))
}

/// The toast alone: its region is always there, and the message in it when there is one.
pub fn toast_region<S: 'static>(
    theme: Theme,
    toast: Option<&Toast>,
    send: impl Fn(&mut S, Out) + 'static,
) -> El {
    toast_view::region(theme, toast, &(Rc::new(send) as Send<S>))
}
