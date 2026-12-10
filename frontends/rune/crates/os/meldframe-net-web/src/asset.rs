//! The request for the bytes of one image (wasm only): `GET /v1/assets/{id}` with `fetch`, with the limit of an upload
//! ([`meldframe_protocol::MAX_ASSET_BYTES`]) held on the wire: a declared length over it is answered at once and the body is cancelled,
//! and a body with no declared length (or one that lies) is read through the stream's reader with a running count and cancelled at the
//! limit, so the page never holds more than the limit and a chunk of it. A redirect is an error: the server's asset route does not
//! redirect, and an answer from somewhere else is not the asset. It sits beside the loop of the link and not in its order, as `upload`
//! does, and the link decides nothing about it.

use crate::config::WebConfig;
use meldframe_net_core::{Fetched, UNAVAILABLE, asset_path, of_asset_answer, of_asset_oversize};
use meldframe_protocol::MAX_ASSET_BYTES;
use wasm_bindgen::JsCast;
use wasm_bindgen_futures::JsFuture;
use web_sys::{ReadableStreamDefaultReader, RequestInit, RequestRedirect, Response};

/// How long the request may take, as for the other requests of the half.
const TIMEOUT_MS: u32 = 20_000;

/// What reading the body came to.
enum Read {
    Bytes(Vec<u8>),
    /// More than the limit: the rest was not read.
    Over,
    Failed,
}

/// Fetch the asset `id`. Never an error: what could not be had is a [`Fetched`] with its code.
pub async fn fetch(config: &WebConfig, id: &str) -> Fetched {
    let Some(path) = asset_path(id) else {
        return Fetched::Failed(UNAVAILABLE);
    };
    let init = RequestInit::new();
    init.set_method("GET");
    init.set_redirect(RequestRedirect::Error);
    init.set_signal(Some(&web_sys::AbortSignal::timeout_with_u32(TIMEOUT_MS)));
    let Some(window) = web_sys::window() else {
        return Fetched::Failed(UNAVAILABLE);
    };
    let promise = window.fetch_with_str_and_init(&format!("{}{path}", config.server), &init);
    let Ok(response) = JsFuture::from(promise).await else {
        return Fetched::Failed(UNAVAILABLE);
    };
    let response: Response = response.unchecked_into();
    // The page's server made this answer up (the Meldframe server did not answer): it is not the asset's.
    let made_up = response
        .headers()
        .get(crate::proxy::PROXY_FAILURE_HEADER)
        .ok()
        .flatten();
    if made_up.is_some() {
        return Fetched::Failed(UNAVAILABLE);
    }
    let status = response.status();
    if status != 200 {
        return of_asset_answer(status, Vec::new());
    }
    let declared = response
        .headers()
        .get("content-length")
        .ok()
        .flatten()
        .and_then(|v| v.parse::<u64>().ok());
    if declared.is_some_and(|n| n > MAX_ASSET_BYTES as u64) {
        if let Some(body) = response.body() {
            let _ = body.cancel();
        }
        return of_asset_oversize(status);
    }
    match read_bounded(&response).await {
        Read::Bytes(bytes) => of_asset_answer(status, bytes),
        Read::Over => of_asset_oversize(status),
        Read::Failed => Fetched::Failed(UNAVAILABLE),
    }
}

/// The body, read chunk by chunk and counted: past the limit the stream is cancelled and nothing more is read. A response with no body
/// is an empty one.
async fn read_bounded(response: &Response) -> Read {
    let Some(body) = response.body() else {
        return Read::Bytes(Vec::new());
    };
    let Ok(reader) = body.get_reader().dyn_into::<ReadableStreamDefaultReader>() else {
        return Read::Failed;
    };
    let mut out: Vec<u8> = Vec::new();
    loop {
        let Ok(step) = JsFuture::from(reader.read()).await else {
            return Read::Failed;
        };
        let get = |name: &str| js_sys::Reflect::get(&step, &name.into()).ok();
        if get("done").and_then(|d| d.as_bool()).unwrap_or(true) {
            return Read::Bytes(out);
        }
        let Some(chunk) = get("value").and_then(|v| v.dyn_into::<js_sys::Uint8Array>().ok()) else {
            return Read::Failed;
        };
        if out.len() as u64 + u64::from(chunk.length()) > MAX_ASSET_BYTES as u64 {
            let _ = reader.cancel();
            return Read::Over;
        }
        out.extend(chunk.to_vec());
    }
}
