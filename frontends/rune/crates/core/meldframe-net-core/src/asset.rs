//! The route that gives the bytes of one image, and what an answer of it comes to, written once for the native and the browser
//! client. A shell fetches an image for the canvas and hands the bytes to the host that decodes them (the limits are the host's).

use meldframe_protocol::{MAX_ASSET_BYTES, is_asset_id};

/// The code of an answer with no usable bytes: the server was not reached, or said something other than the image or a 404.
pub const UNAVAILABLE: &str = "unavailable";
/// The code of an answer over the limit of an upload ([`MAX_ASSET_BYTES`]): the server stores no such image.
pub const TOO_LARGE: &str = "too_large";
/// The code of an answer that holds no bytes at all.
pub const EMPTY: &str = "empty";
/// The code of an asset the server does not have: the web cache's (`packages/web-assets`).
pub const NOT_FOUND: &str = "asset_not_found";

/// `GET`: the bytes of the asset `id`. `None` for an id that is not an asset id (64 lower-case hex digits), so no request is made.
pub fn asset_path(id: &str) -> Option<String> {
    is_asset_id(id).then(|| format!("/v1/assets/{id}"))
}

/// What the request for one asset came to.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Fetched {
    /// The bytes, at most [`MAX_ASSET_BYTES`] of them: not read yet, so not known to be an image.
    Bytes(Vec<u8>),
    /// The server has no asset of that id (for this workspace).
    Missing,
    /// No bytes could be had; the code says why ([`UNAVAILABLE`], [`TOO_LARGE`] or [`EMPTY`]).
    Failed(&'static str),
}

/// What an answer comes to when its body is over [`MAX_ASSET_BYTES`], known before or while it is read (a client stops at the limit
/// and holds no body): a 200 is [`TOO_LARGE`], a 404 is `Missing` whatever its body, anything else is not the image.
pub fn of_asset_oversize(status: u16) -> Fetched {
    match status {
        200 => Fetched::Failed(TOO_LARGE),
        404 => Fetched::Missing,
        _ => Fetched::Failed(UNAVAILABLE),
    }
}

/// What a status and a body come to: only a 200 gives bytes, up to the limit; a 404 is `Missing`; anything else is not the image.
pub fn of_asset_answer(status: u16, body: Vec<u8>) -> Fetched {
    match status {
        200 if body.is_empty() => Fetched::Failed(EMPTY),
        200 if body.len() > MAX_ASSET_BYTES => Fetched::Failed(TOO_LARGE),
        200 => Fetched::Bytes(body),
        404 => Fetched::Missing,
        _ => Fetched::Failed(UNAVAILABLE),
    }
}
