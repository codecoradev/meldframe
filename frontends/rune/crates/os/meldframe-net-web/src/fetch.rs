//! One `fetch` client for every REST call of the half (E8.4.2): every status an answer, not an
//! error, so the app layer reads a refusal the same way it does from the native client. No token
//! is attached: the request is same-origin and the browser sends the credential the page already
//! has (a dev proxy adds the development token to what it forwards). A write says its body is
//! JSON, which the proxy asks of every write.

use crate::config::WebConfig;
use meldframe_net_core::{Answer, Method, NoAnswer};
#[cfg(target_arch = "wasm32")]
use wasm_bindgen::prelude::*;
#[cfg(target_arch = "wasm32")]
use wasm_bindgen_futures::JsFuture;
#[cfg(target_arch = "wasm32")]
use web_sys::{RequestInit, Response};

/// The most text of an answer the half reads: a snapshot of a large file is a few megabytes (the
/// same bound as the native client's).
pub const MAX_ANSWER: u32 = 32 * 1024 * 1024;

/// How long one request may take, from the first byte sent to the last byte read. The loop of the half waits for each request in
/// turn, and nothing else of it runs meanwhile (the app's timer for a stuck attempt included), so a server that accepts the
/// connection and never answers would leave the page at Connecting for ever: the request gives itself up (no answer), and the app
/// backs off and tries again. A load of the largest answer the half reads takes well under this on a loopback or a good link.
#[cfg(target_arch = "wasm32")]
const TIMEOUT_MS: u32 = 20_000;

/// One request. `Err` only when no answer came (the fetch itself failed, or the answer is not
/// text within the bound). The status and the text come back as they are.
///
/// Native (host) builds return [`NoAnswer`] without a network: the half has nothing to say there,
/// and a native caller that reaches it is a wiring mistake.
pub async fn call(
    config: &WebConfig,
    method: Method,
    path: &str,
    body: Option<&str>,
) -> Result<Answer, NoAnswer> {
    #[cfg(not(target_arch = "wasm32"))]
    {
        let _ = (config, method, path, body);
        Err(NoAnswer)
    }
    #[cfg(target_arch = "wasm32")]
    {
        let init = RequestInit::new();
        init.set_method(match method {
            Method::Get => "GET",
            Method::Put => "PUT",
            Method::Post => "POST",
        });
        init.set_signal(Some(&web_sys::AbortSignal::timeout_with_u32(TIMEOUT_MS)));
        if let Some(text) = body {
            init.set_body(&JsValue::from_str(text));
        }
        if let Some(kind) = crate::proxy::content_type(method) {
            let headers = js_sys::Object::new();
            js_sys::Reflect::set(&headers, &"content-type".into(), &kind.into())
                .map_err(|_| NoAnswer)?;
            init.set_headers(&headers);
        }
        let url = format!("{}{path}", config.server);
        let window = web_sys::window().ok_or(NoAnswer)?;
        let promise = window.fetch_with_str_and_init(&url, &init);
        let response: Response = JsFuture::from(promise)
            .await
            .map_err(|_| NoAnswer)?
            .unchecked_into();
        let status: u16 = response.status();
        // The page's server says the Meldframe server did not answer (it made this answer up): that is no answer.
        let marker = response
            .headers()
            .get(crate::proxy::PROXY_FAILURE_HEADER)
            .ok()
            .flatten();
        if marker.is_some() {
            return crate::proxy::answer_of(status, marker.as_deref(), String::new());
        }
        let text_promise = response.text().map_err(|_| NoAnswer)?;
        let text: String = JsFuture::from(text_promise)
            .await
            .ok()
            .and_then(|v| v.as_string())
            .ok_or(NoAnswer)?;
        if text.len() as u64 > u64::from(MAX_ANSWER) {
            return Err(NoAnswer);
        }
        crate::proxy::answer_of(status, None, text)
    }
}
