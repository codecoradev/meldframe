//! The route of one image's bytes and what an answer of it comes to, written once for the native and the browser client.

use meldframe_protocol::{MAX_ASSET_BYTES, is_asset_id};

// The codes of an answer with no bytes: the server was not reached or said something else (unavailable), a body over the limit of an
// upload that the server stores no such image of (too large), or a body with nothing in it (empty).
pub const UNAVAILABLE: &str = "unavailable";
pub const TOO_LARGE: &str = "too_large";
pub const EMPTY: &str = "empty";

/// `GET`: the bytes of the asset `id`. `None` for an id that is not an asset id (64 lower-case hex digits): no request is made.
pub fn asset_path(id: &str) -> Option<String> {
    is_asset_id(id).then(|| format!("/v1/assets/{id}"))
}

/// What the request for one asset came to: its bytes (at most [`MAX_ASSET_BYTES`], not known to be an image), that the server has
/// none of that id for this workspace, or no bytes and a code why ([`UNAVAILABLE`], [`TOO_LARGE`] or [`EMPTY`]).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Fetched {
    Bytes(Vec<u8>),
    Missing,
    Failed(&'static str),
}

/// What a status and a body come to: only a 200 gives bytes, up to the limit; a 404 is `Missing`; anything else is not the image.
/// `None` is a body over [`MAX_ASSET_BYTES`] that a client stopped reading at the limit: a 200 that long is [`TOO_LARGE`].
pub fn of_asset_answer(status: u16, body: Option<Vec<u8>>) -> Fetched {
    match (status, body) {
        (200, Some(b)) if b.is_empty() => Fetched::Failed(EMPTY),
        (200, Some(b)) if b.len() <= MAX_ASSET_BYTES => Fetched::Bytes(b),
        (200, _) => Fetched::Failed(TOO_LARGE),
        (404, _) => Fetched::Missing,
        _ => Fetched::Failed(UNAVAILABLE),
    }
}
