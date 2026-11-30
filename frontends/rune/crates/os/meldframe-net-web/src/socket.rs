//! The live socket of one file over the browser's `WebSocket` (`web_sys`): text in, text out, and
//! what happened as an [`Event`]. The shapes are the native client's (`meldframe_net::socket::Event`),
//! so one driver reads both.
//!
//! The browser refuses a custom header, so the credential travels the way the page's own requests
//! do: the connection is same-origin and the dev proxy adds the token to what it forwards (a
//! same-origin server needs nothing). The browser also hides the status of a refused handshake, so
//! a subscribe the server will not take arrives as [`Event::Closed`]; the status of a refused
//! snapshot or op is readable, because those go through `fetch` (the app learns the token problem
//! from the load it starts every reconnect from).

#[cfg(target_arch = "wasm32")]
use wasm_bindgen::{JsCast, closure::Closure};
#[cfg(target_arch = "wasm32")]
use web_sys::{ErrorEvent, MessageEvent, WebSocket};

/// What a socket tells its owner.
#[derive(Debug)]
pub enum Event {
    /// A text frame.
    Text(String),
    /// The server closed it, or the handshake was refused (the browser hides which), or it failed
    /// after it was open.
    Closed,
    /// No connection was made, or a frame arrived that is not text (a protocol break).
    Failed,
}

/// An open (or opening) socket. Dropping it closes the connection: the handlers are released first,
/// so the close of our own making reports nothing, then the browser closes the socket.
#[derive(Debug)]
pub struct Socket {
    /// Which socket of the owner this is: what a late event of an old one is told apart by.
    pub id: u64,
    #[cfg(target_arch = "wasm32")]
    inner: SocketParts,
}

/// The socket and the closures that keep its handlers alive.
#[cfg(target_arch = "wasm32")]
#[derive(Debug)]
#[allow(
    dead_code,
    reason = "the closures are read by the browser, not by us; dropping them cuts the events"
)]
struct SocketParts {
    ws: WebSocket,
    /// Kept until the drop, so a message of the socket is not lost mid-life.
    on_message: Closure<dyn FnMut(MessageEvent)>,
    on_close: Closure<dyn FnMut(web_sys::CloseEvent)>,
    on_error: Closure<dyn FnMut(ErrorEvent)>,
}

impl Socket {
    /// Open the live socket of `file` from `after` on (`config` turns them into the same-origin
    /// URL); its events reach `tell` tagged with `id`. `None` when the browser refused to open it
    /// (a URL it does not take); the caller says [`Event::Failed`] to the driver, as the native
    /// half does for a connection that never came to be.
    pub fn open(
        config: &crate::config::WebConfig,
        after: u64,
        id: u64,
        tell: std::sync::Arc<dyn Fn(Event) + Send + Sync>,
    ) -> Option<Socket> {
        #[cfg(not(target_arch = "wasm32"))]
        {
            let _ = (config, after, tell);
            Some(Socket { id })
        }
        #[cfg(target_arch = "wasm32")]
        {
            let ws = WebSocket::new(&config.live_url(after)).ok()?;
            // The server speaks text frames; a binary frame is a protocol break and fails below.
            let on_message = {
                let tell = tell.clone();
                Closure::<dyn FnMut(MessageEvent)>::new(move |msg: MessageEvent| {
                    match msg.data().as_string() {
                        Some(text) => tell(Event::Text(text)),
                        None => tell(Event::Failed),
                    }
                })
            };
            ws.set_onmessage(Some(on_message.as_ref().unchecked_ref()));
            let on_close = {
                let tell = tell.clone();
                Closure::<dyn FnMut(web_sys::CloseEvent)>::new(move |_close| {
                    tell(Event::Closed);
                })
            };
            ws.set_onclose(Some(on_close.as_ref().unchecked_ref()));
            let on_error = {
                let tell = tell.clone();
                Closure::<dyn FnMut(ErrorEvent)>::new(move |_e: ErrorEvent| {
                    // `onerror` carries no detail; the close that follows says what happened.
                    tell(Event::Failed);
                })
            };
            ws.set_onerror(Some(on_error.as_ref().unchecked_ref()));
            Some(Socket {
                id,
                inner: SocketParts {
                    ws,
                    on_message,
                    on_close,
                    on_error,
                },
            })
        }
    }

    /// Write a text frame. `false` when the socket is gone or cannot take the frame yet; the app
    /// layer sends the op again either way (its keys make a send idempotent).
    pub fn send(&self, text: String) -> bool {
        #[cfg(not(target_arch = "wasm32"))]
        {
            let _ = text;
            false
        }
        #[cfg(target_arch = "wasm32")]
        {
            self.inner.ws.send_with_str(&text).is_ok()
        }
    }

    /// Take the socket down now (a `Reconnect` effect or the end of the connection asks for it):
    /// the handlers go first, so the close of our own making reports nothing.
    pub fn close(&self) {
        #[cfg(target_arch = "wasm32")]
        {
            let parts = &self.inner;
            parts.ws.set_onmessage(None);
            parts.ws.set_onclose(None);
            parts.ws.set_onerror(None);
            let _ = parts.ws.close_with_code_and_reason(1000, "reconnect");
        }
    }
}
