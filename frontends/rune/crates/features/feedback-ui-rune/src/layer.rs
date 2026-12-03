//! The four views as the functions a host calls, and the layer the editor lays over the canvas: the empty state, the toast and the
//! banners, in the order the web copy draws them (a later one over an earlier one).

use crate::banner::{Banner, banners};
use crate::empty;
use crate::failure::ErrorPage;
use crate::out::{Out, Send};
use crate::toast::{Toast, ToastUi};
use crate::{banner_view, failure_view, toast_view};
use meldframe_app_model::AppState;
use meldframe_protocol::Node;
use meldframe_ui_rune::bound::Theme;
use rune::{El, el};
use std::rc::Rc;

/// What the layer over the canvas draws.
#[derive(Debug, Clone, Copy)]
pub struct Props<'a> {
    pub theme: Theme,
    /// The connection, the unconfirmed changes and the refusal of the client, all the app layer's.
    pub state: &'a AppState,
    /// The nodes of the file, `App::nodes()`.
    pub nodes: &'a [Node],
    /// Whether the canvas is ready: a canvas that has not started has nothing to say about the file yet. [`empty::shown`] also waits for
    /// the connection to leave `Connecting`, the only sign the app layer gives that the file has loaded.
    pub ready: bool,
    /// Why the canvas could not start (the platform's reason, empty for none), or `None` while it did.
    pub canvas_error: Option<&'a str>,
    pub toast: &'a ToastUi,
}

/// The empty state, the toast and the banners in one element that fills the window and takes no pointer but for what it draws.
pub fn layer<S: 'static>(props: Props<'_>, send: impl Fn(&mut S, Out) + 'static) -> El {
    let send: Send<S> = Rc::new(send);
    let theme = props.theme;
    let mut layer = el()
        .key("feedback")
        .pin(Some(0.0), Some(0.0), Some(0.0), Some(0.0));
    let connection = &props.state.connection;
    if empty::shown(props.ready, props.nodes, connection) {
        let can_add = empty::can_add(connection);
        layer = layer.child(empty::no_frames(theme, can_add, &send));
    }
    layer
        .child(toast_view::region(theme, props.toast.current(), &send))
        .child(banner_view::stack(
            theme,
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

/// The empty state of a file with no frame alone.
pub fn empty_state<S: 'static>(
    theme: Theme,
    can_add: bool,
    send: impl Fn(&mut S, Out) + 'static,
) -> El {
    empty::no_frames(theme, can_add, &(Rc::new(send) as Send<S>))
}

/// The error page, over the whole window.
pub fn error_page<S: 'static>(
    theme: Theme,
    page: &ErrorPage,
    send: impl Fn(&mut S, Out) + 'static,
) -> El {
    failure_view::page(theme, page, &(Rc::new(send) as Send<S>))
}
