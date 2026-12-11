//! The file list in the browser (ADR-0029, slice 2): the requests of `Effect::Files` carried out with `fetch` on the page's own origin,
//! with no file and so no link, and the way to another file, which is a navigation of the page.
//!
//! The requests are `meldframe-net-files`'s (through `meldframe_net_core::call`), the same ones the native client sends, with the
//! same JSON on every write and no token: the browser sends the credential the page has. The answer goes back as the action the app
//! layer reads (`Wire::Files`), a request that got no answer as the status-0 answer of the same route, so the page can say it did not work.
//!
//! Opening a file is a navigation: the address gets `?file=<id>` (the other parts of the query are kept: `live`, `actor`, `root`,
//! `poll`) and the page starts again on it, so the sign-in gate, the load and the socket are the ones a person who followed a link gets.

use meldframe_app_model::{Action, Effect, FilesRequest};
use meldframe_net_core::segment;

/// The address of the page opened on the file `id`: `search` is the query of the page as it is now (`?live=1&file=x`), and the
/// `file` of it is replaced. Only the path and the query: the origin stays the page's, so the path always starts with exactly one
/// slash (a pathname that begins `//host`, or with a backslash, which a browser reads the same way, would otherwise be an address of
/// another origin).
pub fn file_url(pathname: &str, search: &str, id: &str) -> String {
    let kept: Vec<&str> = search
        .trim_start_matches('?')
        .split('&')
        .filter(|pair| !pair.is_empty() && pair.split('=').next() != Some("file"))
        .collect();
    let mut query = kept.join("&");
    if !query.is_empty() {
        query.push('&');
    }
    let path = pathname.trim_start_matches(['/', '\\']);
    format!("/{path}?{query}file={}", segment(id))
}

/// Carry out one request of the file list against the server of `server` (the page's origin). `deliver` gets the action the app layer
/// reads, once, whenever the answer comes. A request that is not one (`FilesRequest::Open`) is ignored: the shell opens the file itself.
/// Outside the browser it does nothing (there is no network here).
pub fn carry_files<F: Fn(Action) + 'static>(server: &str, request: &FilesRequest, deliver: F) {
    let Some(call) = meldframe_net_core::call(
        "",
        &Effect::Files {
            request: request.clone(),
        },
    ) else {
        return;
    };
    #[cfg(target_arch = "wasm32")]
    {
        let server = server.to_owned();
        wasm_bindgen_futures::spawn_local(async move {
            let action =
                match crate::fetch::call_at(&server, call.method, &call.path, call.body.as_deref())
                    .await
                {
                    Ok((status, text)) => (call.answer)(status, text),
                    Err(_) => call.failure,
                };
            deliver(action);
        });
    }
    #[cfg(not(target_arch = "wasm32"))]
    {
        let _ = (server, call, deliver);
    }
}

/// Leave this page for the same page opened on the file `id`. Outside the browser it does nothing.
pub fn open_file(id: &str) {
    #[cfg(target_arch = "wasm32")]
    if let Some(location) = web_sys::window().map(|w| w.location()) {
        let (path, search) = (
            location.pathname().unwrap_or_default(),
            location.search().unwrap_or_default(),
        );
        let _ = location.set_href(&file_url(&path, &search, id));
    }
    #[cfg(not(target_arch = "wasm32"))]
    {
        let _ = id;
    }
}

/// The origin of the page, for the requests that belong to no file. `None` when the page has no window or an origin that is not `http://`.
pub fn page_origin() -> Option<String> {
    #[cfg(target_arch = "wasm32")]
    {
        let origin = web_sys::window()?.location().origin().ok()?;
        crate::WebConfig::of(&origin, "-", "-")
            .ok()
            .map(|c| c.server)
    }
    #[cfg(not(target_arch = "wasm32"))]
    {
        None
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_address_gets_the_file_and_keeps_the_rest_of_the_query() {
        assert_eq!(file_url("/", "", "f_a"), "/?file=f_a");
        assert_eq!(file_url("/", "?live=1", "f_a"), "/?live=1&file=f_a");
        assert_eq!(
            file_url("/editor/", "?live=1&file=old&root=bar", "f_a"),
            "/editor/?live=1&root=bar&file=f_a"
        );
        assert_eq!(file_url("/", "?file=old", "f_a"), "/?file=f_a");
    }

    #[test]
    fn a_path_that_begins_with_slashes_never_leaves_the_origin() {
        for path in [
            "//evil.example/x",
            "///evil.example",
            "/\\evil.example",
            "\\\\evil.example",
            "\\/evil.example",
        ] {
            let url = file_url(path, "?live=1", "f_a");
            assert!(
                url.starts_with('/') && !url.starts_with("//") && !url.starts_with("/\\"),
                "{path:?} gave {url:?}"
            );
            assert!(url.ends_with("?live=1&file=f_a"), "{url:?}");
        }
        assert_eq!(
            file_url("//evil.example/x", "", "f_a"),
            "/evil.example/x?file=f_a"
        );
        assert_eq!(file_url("", "", "f_a"), "/?file=f_a");
    }

    #[test]
    fn the_id_is_one_encoded_value() {
        assert_eq!(file_url("/", "?live=1", "a b&c"), "/?live=1&file=a%20b%26c");
    }

    #[test]
    fn a_name_that_only_starts_like_file_is_kept() {
        assert_eq!(
            file_url("/", "?filename=x&file=y", "z"),
            "/?filename=x&file=z"
        );
    }

    #[test]
    fn the_open_request_is_not_carried_and_nothing_is_delivered_outside_a_browser() {
        carry_files("http://x", &FilesRequest::Open { id: "a".into() }, |_| {
            panic!("nothing is delivered")
        });
        carry_files("http://x", &FilesRequest::FetchPage { after: None }, |_| {
            panic!("nothing is delivered outside a browser")
        });
        assert_eq!(page_origin(), None);
    }
}
