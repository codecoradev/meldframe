//! The browser glue: a [`Cmd`] of the [`Link`] becomes a `fetch`, a `WebSocket` call or a timer, and what the browser says
//! becomes a call of the link. It decides nothing: every rule is in `link.rs`, which is tested natively; what is here is only
//! proven in a browser (`apps/web-rune/scripts/live-e2e.mjs`).
//!
//! All paths are relative to the page's own origin, so the page holds no address and no token (the proxy of the page's server
//! adds the `Authorization` header). The `WebSocket` and `fetch` closures hold the shared state weakly: the socket is owned by it.

use crate::link::{Cmd, Later, Link, PROXY_FAILURE_HEADER, answer_of};
use meldframe_app_model::state::Connection;
use meldframe_app_model::{Action, Effect};
use meldframe_net_core::{Call, Method, NoAnswer, Output, PING_MS, TICK_MS, of_answer};
use std::cell::{Cell, RefCell};
use std::collections::HashMap;
use std::fmt;
use std::rc::Rc;
use wasm_bindgen::JsCast;
use wasm_bindgen::prelude::*;
use wasm_bindgen_futures::{JsFuture, spawn_local};
use web_sys::{
    AbortSignal, CloseEvent, Event, Headers, MessageEvent, ReadableStreamDefaultReader,
    RequestCache, RequestInit, Response, WebSocket,
};

/// How long one request may take, from the first byte sent to the last byte read.
const TIMEOUT_MS: u32 = 15_000;
/// The most text of an answer the shell reads: a snapshot of a large file is a few megabytes.
const MAX_ANSWER: u64 = 32 * 1024 * 1024;

fn now_ms() -> u64 {
    js_sys::Date::now().max(0.0) as u64
}

struct Socket {
    ws: WebSocket,
    _open: Closure<dyn FnMut(Event)>,
    _message: Closure<dyn FnMut(MessageEvent)>,
    _close: Closure<dyn FnMut(CloseEvent)>,
}

/// A pending timer: the browser's handle and the closure that must outlive it.
type Timer = (i32, Closure<dyn FnMut()>);

struct Shared {
    link: RefCell<Link>,
    sink: Box<dyn Fn(Output)>,
    socket: RefCell<Option<Socket>>,
    /// The timers set and not yet fired: the browser's handle and the closure that must outlive it.
    timers: RefCell<HashMap<u64, Timer>>,
    timer_ids: Cell<u64>,
}

/// The running network half. Dropping it stops its two intervals; a request in flight finishes on its own.
pub struct Net {
    shared: Rc<Shared>,
    last: Option<Connection>,
    intervals: Vec<(i32, Closure<dyn FnMut()>)>,
}

impl fmt::Debug for Net {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Net").finish_non_exhaustive()
    }
}

impl Net {
    /// Start loading `file` from the page's own origin. `sink` is called with each output, from a browser callback: it should
    /// queue the output for the app (`AppHandle::update`), not act on the app at once.
    pub fn start(file: &str, sink: impl Fn(Output) + 'static) -> Net {
        let shared = Rc::new(Shared {
            link: RefCell::new(Link::new(file)),
            sink: Box::new(sink),
            socket: RefCell::new(None),
            timers: RefCell::new(HashMap::new()),
            timer_ids: Cell::new(0),
        });
        let mut intervals = Vec::new();
        let (tick, ping) = (shared.clone(), shared.clone());
        intervals.extend(interval(TICK_MS, move || {
            (tick.sink)(Output::Action(Action::Tick { now_ms: now_ms() }));
        }));
        intervals.extend(interval(PING_MS, move || {
            let cmds = ping.link.borrow_mut().ping();
            run(&ping, cmds);
        }));
        let cmds = shared.link.borrow_mut().start();
        run(&shared, cmds);
        Net {
            shared,
            last: None,
            intervals,
        }
    }

    /// Hand over the effects of a dispatch and the connection state after it. Nothing is done when there is no effect and the
    /// state is the one the last call gave.
    pub fn sync(&mut self, effects: Vec<Effect>, connection: &Connection) {
        if effects.is_empty() && self.last.as_ref() == Some(connection) {
            return;
        }
        self.last = Some(*connection);
        let cmds = self.shared.link.borrow_mut().sync(effects, *connection);
        run(&self.shared, cmds);
    }
}

impl Drop for Net {
    fn drop(&mut self) {
        if let Some(window) = web_sys::window() {
            for (id, _) in &self.intervals {
                window.clear_interval_with_handle(*id);
            }
        }
    }
}

fn interval(ms: u64, f: impl FnMut() + 'static) -> Option<(i32, Closure<dyn FnMut()>)> {
    let closure = Closure::<dyn FnMut()>::new(f);
    let id = web_sys::window()?
        .set_interval_with_callback_and_timeout_and_arguments_0(
            closure.as_ref().unchecked_ref(),
            i32::try_from(ms).ok()?,
        )
        .ok()?;
    Some((id, closure))
}

/// Carry out what the link asked for. The link is never borrowed while a command runs, so a command may call it again.
fn run(shared: &Rc<Shared>, cmds: Vec<Cmd>) {
    for cmd in cmds {
        match cmd {
            Cmd::Load { path } => {
                let shared = shared.clone();
                spawn_local(async move {
                    let result = of_answer(fetch(Method::Get, &path, None).await);
                    let cmds = shared.link.borrow_mut().loaded(result, now_ms());
                    run(&shared, cmds);
                });
            }
            Cmd::OpenSocket { id, path } => open(shared, id, &path),
            Cmd::CloseSocket => close(shared),
            Cmd::SendText(text) => {
                let sent = shared
                    .socket
                    .borrow()
                    .as_ref()
                    .is_some_and(|s| s.ws.send_with_str(&text).is_ok());
                if !sent {
                    let cmds = shared.link.borrow_mut().send_failed();
                    run(shared, cmds);
                }
            }
            Cmd::Post {
                epoch,
                key,
                path,
                body,
            } => {
                let shared = shared.clone();
                spawn_local(async move {
                    let result = fetch(Method::Post, &path, Some(&body)).await;
                    let cmds = shared.link.borrow_mut().posted(
                        epoch,
                        key,
                        result.map_err(|NoAnswer| ()),
                        now_ms(),
                    );
                    run(&shared, cmds);
                });
            }
            Cmd::Request(call) => request(shared, call),
            Cmd::After { after_ms, what } => after(shared, after_ms, what),
            Cmd::CancelTimers => {
                let timers: Vec<_> = shared.timers.borrow_mut().drain().map(|(_, t)| t).collect();
                if let Some(window) = web_sys::window() {
                    for (id, _) in &timers {
                        window.clear_timeout_with_handle(*id);
                    }
                }
                // Free the closures once the callback that asked for this has returned.
                spawn_local(async move { drop(timers) });
            }
            Cmd::Out(output) => (shared.sink)(output),
        }
    }
}

/// One request that is not an op: the app is told once, with the raw answer, or by the failure of its request.
fn request(shared: &Rc<Shared>, call: Call) {
    let shared = shared.clone();
    spawn_local(async move {
        let action = match fetch(call.method, &call.path, call.body.as_deref()).await {
            Ok((status, text)) => (call.answer)(status, text),
            Err(NoAnswer) => call.failure,
        };
        (shared.sink)(Output::Action(action));
    });
}

fn after(shared: &Rc<Shared>, after_ms: u64, what: Later) {
    let key = shared.timer_ids.get() + 1;
    shared.timer_ids.set(key);
    let weak = Rc::downgrade(shared);
    let callback = Closure::<dyn FnMut()>::new(move || {
        let Some(shared) = weak.upgrade() else { return };
        // This closure is running: free it after it returns, and forget the timer now so the map holds only what is pending.
        let spent = shared.timers.borrow_mut().remove(&key);
        spawn_local(async move { drop(spent) });
        let cmds = shared.link.borrow().fire(what, now_ms());
        run(&shared, cmds);
    });
    let ms = i32::try_from(after_ms.min(i32::MAX as u64)).unwrap_or(i32::MAX);
    if let Some(Ok(id)) = web_sys::window().map(|w| {
        w.set_timeout_with_callback_and_timeout_and_arguments_0(
            callback.as_ref().unchecked_ref(),
            ms,
        )
    }) {
        shared.timers.borrow_mut().insert(key, (id, callback));
    }
}

/// The address of a path on the page's own origin, as a socket.
fn socket_url(path: &str) -> Option<String> {
    let location = web_sys::window()?.location();
    let scheme = if location.protocol().ok()? == "https:" {
        "wss:"
    } else {
        "ws:"
    };
    Some(format!("{scheme}//{}{path}", location.host().ok()?))
}

fn open(shared: &Rc<Shared>, id: u64, path: &str) {
    let Some(ws) = socket_url(path).and_then(|url| WebSocket::new(&url).ok()) else {
        let cmds = shared.link.borrow_mut().closed(id);
        return run(shared, cmds);
    };
    let (w1, w2, w3) = (
        Rc::downgrade(shared),
        Rc::downgrade(shared),
        Rc::downgrade(shared),
    );
    let on_open = Closure::<dyn FnMut(Event)>::new(move |_| {
        if let Some(s) = w1.upgrade() {
            s.link.borrow_mut().opened(id);
        }
    });
    let on_message = Closure::<dyn FnMut(MessageEvent)>::new(move |e: MessageEvent| {
        // The protocol is text; a binary frame is not a frame of it and is left for the link to find wrong.
        let text = e.data().as_string().unwrap_or_default();
        if let Some(s) = w2.upgrade() {
            let cmds = s.link.borrow_mut().heard(id, &text, now_ms());
            run(&s, cmds);
        }
    });
    let on_close = Closure::<dyn FnMut(CloseEvent)>::new(move |_| {
        if let Some(s) = w3.upgrade() {
            let cmds = s.link.borrow_mut().closed(id);
            run(&s, cmds);
        }
    });
    ws.set_onopen(Some(on_open.as_ref().unchecked_ref()));
    ws.set_onmessage(Some(on_message.as_ref().unchecked_ref()));
    // An error is always followed by a close, which is where it is told.
    ws.set_onclose(Some(on_close.as_ref().unchecked_ref()));
    *shared.socket.borrow_mut() = Some(Socket {
        ws,
        _open: on_open,
        _message: on_message,
        _close: on_close,
    });
}

/// Close the socket now and free its closures after the callback that may be running returns (a closure cannot be dropped while
/// it runs).
fn close(shared: &Rc<Shared>) {
    let old = shared.socket.borrow_mut().take();
    if let Some(socket) = old {
        socket.ws.set_onopen(None);
        socket.ws.set_onmessage(None);
        socket.ws.set_onclose(None);
        let _ = socket.ws.close();
        spawn_local(async move { drop(socket) });
    }
}

/// One same-origin request. Every status is an answer; `Err` only when none came (the network failed, the time ran out, or the
/// answer was not text within the bound).
async fn fetch(method: Method, path: &str, body: Option<&str>) -> Result<(u16, String), NoAnswer> {
    let init = RequestInit::new();
    init.set_method(match method {
        Method::Get => "GET",
        Method::Put => "PUT",
        Method::Post => "POST",
    });
    init.set_cache(RequestCache::NoStore);
    init.set_signal(Some(&AbortSignal::timeout_with_u32(TIMEOUT_MS)));
    if method != Method::Get {
        let headers = Headers::new().map_err(|_| NoAnswer)?;
        headers
            .set("content-type", "application/json")
            .map_err(|_| NoAnswer)?;
        init.set_headers(&headers);
        init.set_body(&JsValue::from_str(body.unwrap_or("{}")));
    }
    let response = JsFuture::from(
        web_sys::window()
            .ok_or(NoAnswer)?
            .fetch_with_str_and_init(path, &init),
    )
    .await
    .map_err(|_| NoAnswer)?
    .dyn_into::<Response>()
    .map_err(|_| NoAnswer)?;
    let too_big = response
        .headers()
        .get("content-length")
        .ok()
        .flatten()
        .and_then(|n| n.parse::<u64>().ok())
        .is_some_and(|n| n > MAX_ANSWER);
    if too_big {
        return Err(NoAnswer);
    }
    // The page's server says the Meldframe server did not answer (it made this response up): that is no answer.
    let marker = response.headers().get(PROXY_FAILURE_HEADER).ok().flatten();
    let status = response.status();
    let text = read_bounded(&response).await?;
    answer_of(status, marker.as_deref(), text)
}

/// The text of a body, read chunk by chunk and given up on past [`MAX_ANSWER`] bytes (a chunked answer has no length to check
/// first). Invalid UTF-8 is replaced, as the native client does.
async fn read_bounded(response: &Response) -> Result<String, NoAnswer> {
    let Some(body) = response.body() else {
        return Ok(String::new());
    };
    let reader: ReadableStreamDefaultReader = body.get_reader().unchecked_into();
    let mut bytes: Vec<u8> = Vec::new();
    loop {
        let chunk = JsFuture::from(reader.read()).await.map_err(|_| NoAnswer)?;
        let done = js_sys::Reflect::get(&chunk, &JsValue::from_str("done"))
            .map_err(|_| NoAnswer)?
            .as_bool();
        if done == Some(true) {
            return Ok(String::from_utf8_lossy(&bytes).into_owned());
        }
        let value = js_sys::Reflect::get(&chunk, &JsValue::from_str("value"))
            .map_err(|_| NoAnswer)?
            .dyn_into::<js_sys::Uint8Array>()
            .map_err(|_| NoAnswer)?;
        if bytes.len() as u64 + u64::from(value.length()) > MAX_ANSWER {
            let _ = reader.cancel();
            return Err(NoAnswer);
        }
        bytes.extend_from_slice(&value.to_vec());
    }
}
