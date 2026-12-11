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
/// backs off and tries again. A load of the largest answer the half reads takes well under this on a loopback or a good link; an
/// upload has more, by its size (`upload_timeout_ms`).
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
    call_at(&config.server, method, path, body).await
}

/// [`call`] for a server named by its origin alone: the requests that belong to no file (the file list) have no [`WebConfig`].
pub async fn call_at(
    server: &str,
    method: Method,
    path: &str,
    body: Option<&str>,
) -> Result<Answer, NoAnswer> {
    #[cfg(not(target_arch = "wasm32"))]
    {
        let _ = (server, method, path, body);
        Err(NoAnswer)
    }
    #[cfg(target_arch = "wasm32")]
    {
        let kind = crate::proxy::content_type(method);
        send(
            server,
            method,
            path,
            kind,
            body.map(JsValue::from_str),
            TIMEOUT_MS,
        )
        .await
    }
}

/// `POST /v1/assets` with the raw bytes of one image, the type of an upload and nothing the page claims about the file (the
/// server tells the type from the bytes). The answer is read as any other: a made-up one is no answer.
pub async fn upload(config: &WebConfig, bytes: &[u8]) -> Result<Answer, NoAnswer> {
    #[cfg(not(target_arch = "wasm32"))]
    {
        let _ = (config, bytes);
        Err(NoAnswer)
    }
    #[cfg(target_arch = "wasm32")]
    {
        let body: JsValue = js_sys::Uint8Array::from(bytes).into();
        let kind = Some(meldframe_net_core::UPLOAD_CONTENT_TYPE);
        let timeout = crate::proxy::upload_timeout_ms(bytes.len());
        send(
            &config.server,
            Method::Post,
            meldframe_net_core::upload_path(),
            kind,
            Some(body),
            timeout,
        )
        .await
    }
}

#[cfg(target_arch = "wasm32")]
async fn send(
    server: &str,
    method: Method,
    path: &str,
    content_type: Option<&str>,
    body: Option<JsValue>,
    timeout_ms: u32,
) -> Result<Answer, NoAnswer> {
    let init = RequestInit::new();
    init.set_method(match method {
        Method::Get => "GET",
        Method::Put => "PUT",
        Method::Post => "POST",
        Method::Delete => "DELETE",
        Method::Patch => "PATCH",
    });
    init.set_signal(Some(&web_sys::AbortSignal::timeout_with_u32(timeout_ms)));
    if let Some(body) = body {
        init.set_body(&body);
    }
    if let Some(kind) = content_type {
        let headers = js_sys::Object::new();
        js_sys::Reflect::set(&headers, &"content-type".into(), &kind.into())
            .map_err(|_| NoAnswer)?;
        init.set_headers(&headers);
    }
    let url = format!("{server}{path}");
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
