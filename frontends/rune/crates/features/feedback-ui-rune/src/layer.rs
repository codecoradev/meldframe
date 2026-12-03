//! The banners as the function a host calls, and the layer the editor lays over the canvas.

use crate::banner::{Banner, banners};
use crate::banner_view;
use crate::out::{Out, Send};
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
}

/// The banners in one element that fills the window and takes no pointer but for what it draws.
pub fn layer<S: 'static>(props: Props<'_>, send: impl Fn(&mut S, Out) + 'static) -> El {
    let send: Send<S> = Rc::new(send);
    el().key("feedback")
        .pin(Some(0.0), Some(0.0), Some(0.0), Some(0.0))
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
