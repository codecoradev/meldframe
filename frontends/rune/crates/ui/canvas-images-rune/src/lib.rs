//! The images of the Rune canvas (E8.3.2): what each asset of an image fill is right now, and the host half that loads it.
//! `canvas-ui-rune` draws an image once its asset is settled in [`LoadedAssets`] and keeps the fill under it otherwise; this crate
//! asks for the bytes ([`ImageHost`]: a shell carries the requests out), reads each file's own header first ([`probe`]: four formats
//! by their magic number, a bound on the sides and on the pixels) and decodes it with the toolkit's cache within limits that are
//! written once, in `host`: the requests in flight, the decoders at work, the images alive and the pixels held, and a longest side
//! the image is decoded to.

mod assets;
mod host;
pub mod probe;

pub use assets::{AssetState, Assets, LoadedAssets, NoAssets};
pub use host::{
    DECODE_PEAK_BYTES_PER_PIXEL, DECODE_SIDE, ImageHost, MAX_ALIVE, MAX_ALIVE_PIXELS, MAX_DECODING,
    MAX_DECODING_SOURCE_PIXELS, MAX_IN_FLIGHT, RETRY_DELAYS_MS, TOO_MANY, UNAVAILABLE, UNDECODABLE,
};
