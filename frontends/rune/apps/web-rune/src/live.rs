//! The live half of the page: it opens the file of the page's own origin through the dev proxy.
//!
//! (E8.4.2, slice 3) `open_live` starts the shell on the page's own
//! origin, reading the file of the dev server through the dev proxy (`scripts/proxy.mjs`, which
//! adds the development token). The page args say which file and actor: `?file=` and `?actor=`,
//! read by [`page_args_of`]; the default actor is the dev token's, which the proxy authenticates as.
//! With no `?file=` the editor root opens the list of the workspace's files (ADR-0029, slice 2) and the
//! bar root (`?root=bar`, what the transport scripts ask for) the seeded file, as before.

#[cfg(target_arch = "wasm32")]
use crate::web;
#[cfg(target_arch = "wasm32")]
use meldframe_desktop::{State, entry_spec};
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

/// The `file` and `actor` of a query string (`?file=x&actor=y`, as `location.search` says it): no
/// file for one that is missing or empty (the page then opens the list of files), the default actor
/// for an actor that is missing or empty. A name the app layer's text rules refuse (not
/// `.` or `..`, no hidden character, within the cap: `meldframe_text`, the rules every other
/// entry of a file name has) is an error with fixed words, not a request: `GET /v1/` answered 404
/// and the page sat at "Reconnecting". The server reads the actor from the credential, not from
/// here, so a wrong `?actor=` is accepted if it is text, and what it costs is in `AGENTS.md`.
#[cfg(any(target_arch = "wasm32", test))]
pub(crate) fn page_args_of(query: &str) -> Result<(Option<String>, String), &'static str> {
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
    let file = (!file.is_empty()).then_some(file);
    let actor = if actor.is_empty() {
        meldframe_net_web::DEFAULT_ACTOR.to_string()
    } else {
        actor
    };
    if let Some(file) = &file {
        meldframe_text::file_name(file).map_err(|_| "?file= is not a usable file name")?;
    }
    meldframe_text::actor(&actor).map_err(|_| "?actor= is not a usable actor name")?;
    Ok((file, actor))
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
pub fn open_live(bar: bool) -> Result<(), JsError> {
    let query = web_sys::window()
        .and_then(|w| w.location().search().ok())
        .unwrap_or_default();
    let (file, actor) = page_args_of(&query).map_err(JsError::new)?;
    open_live_with(file, actor, bar)
}

/// The live page for a signed-in person: the actor is what `/v1/session` answered (the server
/// reads it from the credential), and a `?actor=` in the query still wins, for the scripts that
/// test the transport.
#[cfg(target_arch = "wasm32")]
#[wasm_bindgen]
pub fn open_live_actor(bar: bool, actor: String) -> Result<(), JsError> {
    let query = web_sys::window()
        .and_then(|w| w.location().search().ok())
        .unwrap_or_default();
    let (file, from_query) = page_args_of(&query).map_err(JsError::new)?;
    // What the server answered is text like any other that enters the page (U9): it passes the actor rule
    // before it reaches the app layer.
    meldframe_text::actor(&actor)
        .map_err(|_| JsError::new("the server named an actor that is not usable"))?;
    let actor = if from_query == meldframe_net_web::DEFAULT_ACTOR {
        actor
    } else {
        from_query
    };
    open_live_with(file, actor, bar)
}

#[cfg(target_arch = "wasm32")]
fn open_live_with(file: Option<String>, actor: String, bar: bool) -> Result<(), JsError> {
    let origin = web_sys::window()
        .and_then(|w| w.location().origin().ok())
        .ok_or_else(|| JsError::new("the page has no origin"))?;
    let query = web_sys::window()
        .and_then(|w| w.location().search().ok())
        .unwrap_or_default();
    // No file: the editor root lists the workspace's files, the bar root keeps the seeded one.
    let file = match (file, bar) {
        (Some(file), _) => Some(file),
        (None, true) => Some(meldframe_net_web::DEFAULT_FILE.to_string()),
        (None, false) => None,
    };
    let mut state = match file {
        Some(file) => {
            let config = WebConfig::of(&origin, file, actor)
                .map_err(|e| JsError::new(&e.to_string()))?
                .with_fallback(crate::poll::fallback_of(&query));
            // A file pasted or dropped on the page goes to the server of the page's own origin.
            crate::intake::install(config.clone());
            State::connect_web(config)
        }
        None => {
            // The list asks the page's own origin, which `WebConfig` checks (http or https, no credentials in it).
            let config =
                WebConfig::of(&origin, "-", actor).map_err(|e| JsError::new(&e.to_string()))?;
            State::files_web(&config.server, &config.actor)
        }
    };
    state.set_export_io(crate::export_io::web());
    // The Activity panel's times are written in the zone the host names (`State::set_utc_offset_min`; the app
    // layer reads no system zone itself). The browser knows the person's zone: `getTimezoneOffset` answers
    // minutes west of UTC, the app layer wants minutes east, so the sign flips.
    let offset_min = -js_sys::Date::new_0().get_timezone_offset() as i32;
    state.set_utc_offset_min(offset_min);
    START.with(|s| *s.borrow_mut() = Some(state));
    App::new(entry_spec(bar, init))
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
            assert_eq!(
                page_args_of(query).unwrap().0.as_deref(),
                Some("f x"),
                "{query}"
            );
        }
        // A plus that is meant is `%2B`, and `URLSearchParams` writes it so.
        assert_eq!(
            page_args_of("?file=f%2Bx").unwrap().0.as_deref(),
            Some("f+x")
        );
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
    fn a_missing_or_empty_file_is_none_and_a_missing_actor_is_the_default() {
        let list_first = (None, meldframe_net_web::DEFAULT_ACTOR.to_string());
        assert_eq!(page_args_of(""), Ok(list_first.clone()));
        assert_eq!(page_args_of("?live=1&file=&actor="), Ok(list_first));
        assert_eq!(
            page_args_of("?actor=user:dev&file=f1"),
            Ok((Some("f1".to_string()), "user:dev".to_string()))
        );
        assert_eq!(
            page_args_of("?live=1"),
            Ok((None, meldframe_net_web::DEFAULT_ACTOR.to_string()))
        );
    }

    #[test]
    fn a_name_the_text_rules_refuse_is_an_error_not_a_request() {
        // `.` and `..` made `GET /v1/files/..` which the browser turns into `GET /v1/`; the others are the rules of every file name.
        for query in [
            "?file=..",
            "?file=%2E%2E",
            "?file=.",
            "?file=%2e",
            "?file=a%00b",
            "?file=%E2%80%AEx",
            "?file=%20%20",
        ] {
            assert_eq!(
                page_args_of(query),
                Err("?file= is not a usable file name"),
                "{query}"
            );
        }
        assert_eq!(
            page_args_of(&format!("?file={}", "a".repeat(129))),
            Err("?file= is not a usable file name")
        );
        assert_eq!(
            page_args_of("?actor=%E2%80%AEx"),
            Err("?actor= is not a usable actor name")
        );
        // A name with dots in it, or of three dots, is a name.
        for query in ["?file=a.b", "?file=...", "?file=.hidden"] {
            assert!(page_args_of(query).is_ok(), "{query}");
        }
    }
}
