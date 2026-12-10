//! The request for the bytes of one image (wasm only): `GET /v1/assets/{id}` with `fetch`, read as bytes, with the limits of an upload
//! ([`meldframe_protocol::MAX_ASSET_BYTES`]) checked on the declared length before the body is read and on the length read. It sits
//! beside the loop of the link and not in its order, as `upload` does, and the link decides nothing about it.

use crate::config::WebConfig;
use meldframe_net_core::{Fetched, UNAVAILABLE, asset_path, of_asset_answer};
use meldframe_protocol::MAX_ASSET_BYTES;
use wasm_bindgen::JsCast;
use wasm_bindgen_futures::JsFuture;
use web_sys::{RequestInit, Response};

/// How long the request may take, as for the other requests of the half.
const TIMEOUT_MS: u32 = 20_000;

/// Fetch the asset `id`. Never an error: what could not be had is a [`Fetched`] with its code.
pub async fn fetch(config: &WebConfig, id: &str) -> Fetched {
    let Some(path) = asset_path(id) else {
        return Fetched::Failed(UNAVAILABLE);
    };
    let init = RequestInit::new();
    init.set_method("GET");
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
        return of_asset_answer(status, vec![0; MAX_ASSET_BYTES + 1]);
    }
    let Ok(buffer) = response.array_buffer() else {
        return Fetched::Failed(UNAVAILABLE);
    };
    let Ok(buffer) = JsFuture::from(buffer).await else {
        return Fetched::Failed(UNAVAILABLE);
    };
    of_asset_answer(status, js_sys::Uint8Array::new(&buffer).to_vec())
}
