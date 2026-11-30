//! The live half of the page (E8.4.2, slice 3): `open_live` starts the shell on the page's own
//! origin, reading the file of the dev server through the dev proxy (`scripts/proxy.mjs`, which
//! adds the development token). The page args say which file and actor: `?file=` and `?actor=`,
//! read by [`page_args`]; the defaults are the seeded file and the dev token's actor, which the
//! proxy authenticates as.

use crate::web;
use meldframe_desktop::{State, spec};
use meldframe_net_web::WebConfig;
use rune::{App, Runtime};
use std::cell::RefCell;
use wasm_bindgen::prelude::*;

thread_local! {
    /// The state `open_live` made, until the app takes it: an app spec takes its first state from
    /// a plain function.
    static START: RefCell<Option<State>> = const { RefCell::new(None) };
}

fn init() -> State {
    START
        .with(|s| s.borrow_mut().take())
        .expect("open_live made the state before the app started")
}

/// The `file` and `actor` of the page's query string (`?file=x&actor=y`), or the defaults. A name
/// that is not text is the default; the server reads the actor from the credential, not from here.
fn page_args() -> (String, String) {
    #[cfg(target_arch = "wasm32")]
    {
        let query = web_sys::window()
            .map(|w| w.location().search().unwrap_or_default())
            .unwrap_or_default();
        let one = |name: &str| {
            for pair in query.trim_start_matches('?').split('&') {
                let (k, v) = pair.split_once('=').unwrap_or((pair, ""));
                if k == name {
                    return percent_decode(v);
                }
            }
            String::new()
        };
        let file = one("file");
        let actor = one("actor");
        (
            if file.is_empty() {
                meldframe_net_web::DEFAULT_FILE.to_string()
            } else {
                file
            },
            if actor.is_empty() {
                meldframe_net_web::DEFAULT_ACTOR.to_string()
            } else {
                actor
            },
        )
    }
    #[cfg(not(target_arch = "wasm32"))]
    {
        (
            meldframe_net_web::DEFAULT_FILE.to_string(),
            meldframe_net_web::DEFAULT_ACTOR.to_string(),
        )
    }
}

/// `%41` is `A`; a `%` that does not start a two-hex-digit escape is itself. `%2F` stays as it
/// is read here: the path builders of net-core re-encode the segment.
#[cfg(target_arch = "wasm32")]
fn percent_decode(raw: &str) -> String {
    let bytes = raw.as_bytes();
    let hex = |b: Option<&u8>| b.and_then(|c| (*c as char).to_digit(16));
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        match (bytes[i], hex(bytes.get(i + 1)), hex(bytes.get(i + 2))) {
            (b'%', Some(h), Some(l)) => {
                out.push((h * 16 + l) as u8);
                i += 3;
            }
            (byte, _, _) => {
                out.push(byte);
                i += 1;
            }
        }
    }
    String::from_utf8_lossy(&out).into_owned()
}

/// Start the shell connected to the dev server over the page's own origin (`open` stays for the
/// scene-only build and its smoke). Fails, with the reason, when the page has no `http://` origin.
#[wasm_bindgen]
pub fn open_live() -> Result<(), JsError> {
    let (file, actor) = page_args();
    let config = WebConfig::from_window(file, actor).map_err(|e| JsError::new(&e.to_string()))?;
    START.with(|s| *s.borrow_mut() = Some(State::connect_web(config)));
    App::new(spec(init))
        .on_frame_drawn(publish)
        .try_run()
        .map_err(|e| JsError::new(&format!("{e:?}")))
}

/// Put the tree of the frame just drawn where the page can read it (the same dump `open` uses).
fn publish(rt: &Runtime<State>) {
    web::publish_tree(rt);
}
