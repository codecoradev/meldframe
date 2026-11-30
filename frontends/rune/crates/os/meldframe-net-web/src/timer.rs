//! Time in the browser: the wall clock (`Date.now`) the app layer's stamps are written with, and
//! the one [`Sleeper`] the loop sleeps on (a wake ends the sleep at once, so an op the shell sends
//! mid-tick never waits out the tick). The native half has `recv_timeout` for the same job.

use std::cell::Cell;
use std::rc::Rc;
use wasm_bindgen::JsCast;
use wasm_bindgen::prelude::Closure;

/// The wall clock in milliseconds, the way the app layer's stamps read (`Date.now`). The native
/// clock (`std::time`) panics on wasm32, so the machine keeps [`Moment`]s, not `Instant`s.
pub fn now_ms() -> u64 {
    js_sys::Date::now() as u64
}

/// A point of the machine's clock: the wall clock in milliseconds.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub struct Moment(u64);

impl Moment {
    /// Now.
    pub fn now() -> Moment {
        Moment(now_ms())
    }

    /// `now + ms`.
    pub fn after(ms: u64) -> Moment {
        Moment(now_ms().saturating_add(ms))
    }

    /// How far it is from now (`0` when it is due or past).
    pub fn ms_until(self) -> u64 {
        now_ms().saturating_sub(self.0)
    }

    /// Whether it is due (now or past).
    pub fn is_due(self) -> bool {
        now_ms() >= self.0
    }
}

/// The loop's sleep: `setTimeout` that the next `wake_now` cuts short. Clones share one wake flag,
/// so the task and anything that holds a clone wake the same sleep.
pub struct Sleeper {
    /// Set when a wake arrives while no sleep is waiting: the next `wait` ends at once.
    pending: Rc<Cell<bool>>,
}

impl Sleeper {
    pub fn new() -> Sleeper {
        Sleeper {
            pending: Rc::new(Cell::new(false)),
        }
    }

    /// Cut the running sleep short (or remember the wake for the next one).
    pub fn wake_now(&self) {
        self.pending.set(true);
    }

    /// Sleep up to `ms` milliseconds, or until a wake. A timer that cannot be made (no window)
    /// answers at once, which keeps the loop turning at the app layer's own pace.
    pub async fn wait(&self, ms: u64) {
        if self.pending.replace(false) {
            return;
        }
        let promise = sleep_promise(ms.min(u32::MAX as u64) as i32);
        let _ = wasm_bindgen_futures::JsFuture::from(promise).await;
    }
}

/// `setTimeout` as a promise: it answers when the timer fires or the page closes it.
fn sleep_promise(ms: i32) -> js_sys::Promise {
    js_sys::Promise::new(&mut |resolve, _| {
        // A one-shot closure handed to the browser: `once_into_js` gives the timer a function it
        // keeps, and the callback frees itself after its one call.
        let keep = Closure::once_into_js(move || {
            let _ = resolve.call0(&wasm_bindgen::JsValue::NULL);
        });
        let window = web_sys::window().expect("a window to sleep in");
        let callback = keep
            .dyn_ref::<js_sys::Function>()
            .expect("the timer callback is a function");
        window
            .set_timeout_with_callback_and_timeout_and_arguments_0(callback, ms)
            .expect("a timer");
    })
}
