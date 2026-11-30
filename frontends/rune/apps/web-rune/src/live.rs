//! The live half of the page (E8.4.2, slice 3): `open_live` starts the shell on the page's own
//! origin, reading the file of the dev server through the dev proxy (`scripts/proxy.mjs`, which
//! adds the development token). The page args say which file and actor: `?file=` and `?actor=`,
//! read by [`page_args_of`]; the defaults are the seeded file and the dev token's actor, which the
//! proxy authenticates as.

#[cfg(target_arch = "wasm32")]
use crate::web;
#[cfg(target_arch = "wasm32")]
use meldframe_desktop::{State, spec};
#[cfg(target_arch = "wasm32")]
use meldframe_net_web::WebConfig;
#[cfg(target_arch = "wasm32")]
use rune::{App, Runtime};
#[cfg(target_arch = "wasm32")]
use std::cell::RefCell;
#[cfg(target_arch = "wasm32")]
use wasm_bindgen::prelude::*;

#[cfg(target_arch = "wasm32")]
thread_local! {
    /// The state `open_live` made, until the app takes it: an app spec takes its first state from
    /// a plain function.
    static START: RefCell<Option<State>> = const { RefCell::new(None) };
}

#[cfg(target_arch = "wasm32")]
fn init() -> State {
    START
        .with(|s| s.borrow_mut().take())
        .expect("open_live made the state before the app started")
}

/// The `file` and `actor` of a query string (`?file=x&actor=y`, as `location.search` says it), or
/// the defaults for one that is missing or empty. The server reads the actor from the credential,
/// not from here.
#[cfg(any(target_arch = "wasm32", test))]
pub(crate) fn page_args_of(query: &str) -> (String, String) {
    let one = |name: &str| {
        for pair in query.trim_start_matches('?').split('&') {
            let (k, v) = pair.split_once('=').unwrap_or((pair, ""));
            if k == name {
                return percent_decode(v);
            }
        }
        String::new()
    };
    let (file, actor) = (one("file"), one("actor"));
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

/// A query value as a form writes it: `%41` is `A`, `+` is a space (the page of a refused browser
/// writes the query again with `URLSearchParams`, which turns a space into `+`, so a name with a
/// space reaches this function either way) and a `+` that is meant is `%2B`. A `%` that does not
/// start a two-hex-digit escape is itself. `%2F` stays as it is read here: the path builders of
/// net-core encode the segment again.
#[cfg(any(target_arch = "wasm32", test))]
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
            (b'+', _, _) => {
                out.push(b' ');
                i += 1;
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
#[cfg(target_arch = "wasm32")]
#[wasm_bindgen]
pub fn open_live() -> Result<(), JsError> {
    let query = web_sys::window()
        .and_then(|w| w.location().search().ok())
        .unwrap_or_default();
    let (file, actor) = page_args_of(&query);
    let config = WebConfig::from_window(file, actor).map_err(|e| JsError::new(&e.to_string()))?;
    START.with(|s| *s.borrow_mut() = Some(State::connect_web(config)));
    App::new(spec(init))
        .on_frame_drawn(publish)
        .try_run()
        .map_err(|e| JsError::new(&format!("{e:?}")))
}

/// Put the tree of the frame just drawn where the page can read it (the same dump `open` uses).
#[cfg(target_arch = "wasm32")]
fn publish(rt: &Runtime<State>) {
    web::publish_tree(rt);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_space_reaches_the_app_as_a_space_whichever_way_the_query_wrote_it() {
        // `%20` is what the address bar keeps, `+` is what `URLSearchParams` writes again (the page of a refused browser).
        for query in ["?live=1&file=f%20x", "?live=1&file=f+x"] {
            assert_eq!(page_args_of(query).0, "f x", "{query}");
        }
        // A plus that is meant is `%2B`, and `URLSearchParams` writes it so.
        assert_eq!(page_args_of("?file=f%2Bx").0, "f+x");
    }

    #[test]
    fn escapes_are_read_and_a_percent_that_starts_none_is_itself() {
        assert_eq!(percent_decode("%41b"), "Ab");
        assert_eq!(percent_decode("%C3%A9"), "é");
        assert_eq!(percent_decode("100%"), "100%");
        assert_eq!(percent_decode("%zz"), "%zz");
        assert_eq!(percent_decode("a%2Fb"), "a/b");
    }

    #[test]
    fn a_missing_or_empty_name_is_the_default() {
        let defaults = (
            meldframe_net_web::DEFAULT_FILE.to_string(),
            meldframe_net_web::DEFAULT_ACTOR.to_string(),
        );
        assert_eq!(page_args_of(""), defaults);
        assert_eq!(page_args_of("?live=1&file=&actor="), defaults);
        assert_eq!(
            page_args_of("?actor=user:dev&file=f1"),
            ("f1".to_string(), "user:dev".to_string())
        );
    }
}
