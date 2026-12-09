//! Time in the browser: the wall clock (`Date.now`) the app layer's stamps are written with, the
//! monotonic clock (`performance.now`) the machine's own timers run on, and the one [`Sleeper`] the loop sleeps on (a wake ends the sleep at once, so an op the shell sends
//! mid-tick never waits out the tick). The native half has `recv_timeout` for the same job.

use crate::clock::whole_ms;
use std::cell::RefCell;
use std::rc::Rc;
use wasm_bindgen::JsCast;
use wasm_bindgen::prelude::Closure;

/// The wall clock in milliseconds, the way the app layer's stamps read (`Date.now`). The native
/// clock (`std::time`) panics on wasm32, so the machine keeps [`Moment`]s, not `Instant`s.
pub fn now_ms() -> u64 {
    whole_ms(js_sys::Date::now())
}

/// Milliseconds on a clock that never goes back: `performance.now()`, which a person or an NTP
/// step cannot move, where the page has it, and the wall clock where it has not. The machine's
/// timers (the tick, the ping, a backoff) are moments of this clock: on the wall clock a step back
/// of an hour left every timer due an hour later. Only moments of this clock are compared with
/// each other; it counts from the page's start, so it is not a time to show or to send.
fn monotonic_ms() -> u64 {
    let performance = js_sys::Reflect::get(&js_sys::global(), &"performance".into()).ok();
    let now = performance.and_then(|performance| {
        let now = js_sys::Reflect::get(&performance, &"now".into()).ok()?;
        now.dyn_into::<js_sys::Function>()
            .ok()?
            .call0(&performance)
            .ok()?
            .as_f64()
    });
    now.map_or_else(now_ms, whole_ms)
}

/// The clocks of the link: `performance.now()` for its timers and `Date.now()` for the stamps of the app layer.
#[derive(Debug, Clone, Copy, Default)]
pub struct BrowserClock;

impl meldframe_net_core::link::Clock for BrowserClock {
    fn mono_ms(&self) -> u64 {
        monotonic_ms()
    }

    fn wall_ms(&self) -> u64 {
        now_ms()
    }
}

/// The loop's sleep: `setTimeout` that the next `wake_now` cuts short. Clones of the owner's
/// `Rc` share one state, so the task and anything that holds the sleeper wake the same sleep.
pub struct Sleeper {
    state: Rc<RefCell<Sleep>>,
}

#[derive(Default)]
struct Sleep {
    /// Set when a wake arrives while no sleep is waiting: the next `wait` ends at once.
    pending: bool,
    /// The way out of the sleep that is waiting now (it resolves its promise).
    running: Option<js_sys::Function>,
}

impl Sleeper {
    pub fn new() -> Sleeper {
        Sleeper {
            state: Rc::new(RefCell::new(Sleep::default())),
        }
    }

    /// Cut the running sleep short, or remember the wake for the next one.
    pub fn wake_now(&self) {
        let running = {
            let mut state = self.state.borrow_mut();
            let running = state.running.take();
            state.pending = running.is_none();
            running
        };
        if let Some(resolve) = running {
            let _ = resolve.call0(&wasm_bindgen::JsValue::NULL);
        }
    }

    /// Sleep up to `ms` milliseconds, or until a wake. A timer that cannot be made (no window)
    /// answers at once, which keeps the loop turning at the app layer's own pace.
    pub async fn wait(&self, ms: u64) {
        if std::mem::take(&mut self.state.borrow_mut().pending) {
            return;
        }
        let promise = sleep_promise(ms.min(i32::MAX as u64) as i32, &self.state);
        let _ = wasm_bindgen_futures::JsFuture::from(promise).await;
        self.state.borrow_mut().running = None;
    }
}

/// `setTimeout` as a promise: it answers when the timer fires, or when `wake_now` calls the
/// resolver it left in `state`.
fn sleep_promise(ms: i32, state: &Rc<RefCell<Sleep>>) -> js_sys::Promise {
    js_sys::Promise::new(&mut |resolve, _| {
        state.borrow_mut().running = Some(resolve.clone());
        // A one-shot closure handed to the browser: `once_into_js` gives the timer a function it
        // keeps, and the callback frees itself after its one call.
        let keep = Closure::once_into_js(move || {
            let _ = resolve.call0(&wasm_bindgen::JsValue::NULL);
        });
        let Some(window) = web_sys::window() else {
            // No timer to wait on: the sleep is over at once.
            let _ = keep
                .dyn_ref::<js_sys::Function>()
                .map(|f| f.call0(&wasm_bindgen::JsValue::NULL));
            return;
        };
        let callback = keep
            .dyn_ref::<js_sys::Function>()
            .expect("the timer callback is a function");
        let _ = window.set_timeout_with_callback_and_timeout_and_arguments_0(callback, ms);
    })
}
