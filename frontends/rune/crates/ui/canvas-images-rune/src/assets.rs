//! The images of image fills, as the canvas sees them: what each asset is right now (not asked yet, loading, decoded, not in the
//! workspace, or failed), kept by the host and read by the painter. The painter decides nothing about an asset and fetches
//! nothing: a host that has a way to load bytes (an `os` crate, once there is one) asks [`LoadedAssets::take_wanted`] which ids the
//! scene wants, decodes them and settles each with [`LoadedAssets::ready`], [`LoadedAssets::missing`] or [`LoadedAssets::failed`].
//!
//! The states are those of the web client's cache (`packages/web-assets`): `loading`, `ready`, `missing` (the server says the
//! asset is not there: `asset_not_found`) and `failed` (anything else). Only a ready image is drawn; until then, and for a
//! missing or a failed one, the node shows its fill and its gradient, as the web canvas does (`apps/web/src/canvas/stage.ts`,
//! `updateBody`), and the web editor says it once ([`LoadedAssets::problems`] gives the ids and codes; saying it is the shell's).

use meldframe_protocol::is_asset_id;
use meldframe_text::identifier;
use rune::Pixels;
use std::cell::{Cell, RefCell};
use std::collections::{BTreeMap, BTreeSet};

/// The code of an id that is not an asset id: the web cache's (`packages/web-assets`, `isAssetId`).
const INVALID: &str = "invalid";
/// The longest an id or a code is kept to be shown, in characters (and four times that in bytes): what the shell says of a
/// problem is cut to this, whatever the file or the host sent (rule U9).
const MAX_SHOWN: usize = 64;
/// How many ids that are not asset ids are kept for the report. A file can hold any number of them, and each is answered as
/// failed without being stored, so what a hostile file costs is this many short, cleaned texts and no more.
const MAX_INVALID: usize = 32;

/// What an asset is now.
#[derive(Debug, Clone)]
pub enum AssetState {
    /// Asked for, no answer yet; also what an asset nobody has settled is.
    Loading,
    /// Decoded, ready to draw.
    Ready(Pixels),
    /// The server has no asset of that id; the code is the server's.
    Missing(String),
    /// The request or the decoding failed; the code says how.
    Failed(String),
}

/// Where the painter reads the state of an asset.
pub trait Assets {
    /// The state of the asset `id`, and the first ask for it when nobody has asked yet.
    fn state(&self, id: &str) -> AssetState;
    /// A number that is different whenever any asset changed state, so a held scene is built again when an image arrives.
    fn version(&self) -> u64;
}

/// No assets at all: every image is loading for ever, so an image fill draws its fill and gradient only.
#[derive(Debug, Default, Clone, Copy)]
pub struct NoAssets;

impl Assets for NoAssets {
    fn state(&self, _: &str) -> AssetState {
        AssetState::Loading
    }
    fn version(&self) -> u64 {
        0
    }
}

/// The assets a host has settled, by id. The host's loader fills it and the canvas reads it.
///
/// Only an asset id (`meldframe_protocol::is_asset_id`: 64 lower-case hex digits) is looked after: an id of the file that is not
/// one is `Failed("invalid")` at every ask, is never queued for a loader and is never stored whole, a host cannot settle one, and
/// the codes a host hands back are made safe and cut (`meldframe_text::identifier`, 64 characters). So what the map and the queue
/// hold is bounded by the asset ids the file's image fills name (and the host settles), and what [`LoadedAssets::problems`] says
/// of the rest by [`MAX_INVALID`] cleaned texts of at most 64 characters.
#[derive(Debug, Default)]
pub struct LoadedAssets {
    states: RefCell<BTreeMap<String, AssetState>>,
    /// The ids that were not asset ids, cleaned and cut, at most [`MAX_INVALID`].
    invalid: RefCell<BTreeSet<String>>,
    wanted: RefCell<Vec<String>>,
    version: Cell<u64>,
}

impl LoadedAssets {
    /// An image that decoded to `width` by `height` pixels of straight-alpha RGBA.
    pub fn ready(&self, id: &str, width: u32, height: u32, rgba: Vec<u8>) {
        let pixels = Pixels::new();
        pixels.set(width, height, rgba);
        self.settle(id, AssetState::Ready(pixels));
    }

    /// An image whose decoder has finished: `pixels` is the toolkit's handle on it (`rune::ImageCache`), which keeps the decoded image
    /// alive for as long as it is held here and by an element that draws it.
    pub fn decoded(&self, id: &str, pixels: Pixels) {
        self.settle(id, AssetState::Ready(pixels));
    }

    /// Whether the asset `id` is decoded and ready to draw. It asks nothing of the loader: unlike [`Assets::state`] it is not the first
    /// ask for an asset.
    pub fn is_ready(&self, id: &str) -> bool {
        matches!(self.states.borrow().get(id), Some(AssetState::Ready(_)))
    }

    /// The decoded image of `id` is let go to make room for another: the asset is loading again (the node shows its fill, and the
    /// scene is built again without the image). The host asks for it again when there is room.
    pub fn evicted(&self, id: &str) {
        let mut states = self.states.borrow_mut();
        if let Some(s @ AssetState::Ready(_)) = states.get_mut(id) {
            *s = AssetState::Loading;
            self.version.set(self.version.get() + 1);
        }
    }

    /// The asset `id` is being asked for again after a refusal that may pass (no room, or an answer that did not come): it is loading
    /// again. Nothing a painter shows changes (a failed asset and a loading one both draw the fill), so the scene is not built again.
    pub fn reloading(&self, id: &str) {
        if let Some(s @ AssetState::Failed(_)) = self.states.borrow_mut().get_mut(id) {
            *s = AssetState::Loading;
        }
    }

    /// Forget every asset that is not in `keep`, and every id waiting to be asked for that is not in it: the scene no longer names
    /// them, so what was held for them (a decoded image can be megabytes) goes. An id named again later is asked for again.
    pub fn keep_only(&self, keep: &BTreeSet<String>) {
        self.states.borrow_mut().retain(|id, _| keep.contains(id));
        self.wanted.borrow_mut().retain(|id| keep.contains(id));
    }

    /// The server has no asset of that id.
    pub fn missing(&self, id: &str, code: &str) {
        self.settle(id, AssetState::Missing(shown(code)));
    }

    /// The asset could not be loaded or decoded.
    pub fn failed(&self, id: &str, code: &str) {
        self.settle(id, AssetState::Failed(shown(code)));
    }

    /// The ids the scene asked for that nobody has settled or been handed yet, once each, in the order they were asked.
    pub fn take_wanted(&self) -> Vec<String> {
        std::mem::take(&mut *self.wanted.borrow_mut())
    }

    /// The ids that are missing or failed, with their codes, by id: what the shell says once for each. The ids that were not
    /// asset ids come last, cleaned and cut, with the code `invalid`.
    pub fn problems(&self) -> Vec<(String, String)> {
        let kept = self
            .states
            .borrow()
            .iter()
            .filter_map(|(id, s)| match s {
                AssetState::Missing(code) | AssetState::Failed(code) => {
                    Some((id.clone(), code.clone()))
                }
                _ => None,
            })
            .collect::<Vec<_>>();
        let invalid = self.invalid.borrow();
        kept.into_iter()
            .chain(invalid.iter().map(|id| (id.clone(), INVALID.to_owned())))
            .collect()
    }

    fn settle(&self, id: &str, state: AssetState) {
        if !is_asset_id(id) {
            return;
        }
        self.states.borrow_mut().insert(id.to_owned(), state);
        self.version.set(self.version.get() + 1);
    }
}

impl Assets for LoadedAssets {
    fn state(&self, id: &str) -> AssetState {
        if !is_asset_id(id) {
            let mut invalid = self.invalid.borrow_mut();
            if invalid.len() < MAX_INVALID {
                invalid.insert(shown(id));
            }
            return AssetState::Failed(INVALID.to_owned());
        }
        if let Some(s) = self.states.borrow().get(id) {
            return s.clone();
        }
        self.states
            .borrow_mut()
            .insert(id.to_owned(), AssetState::Loading);
        self.wanted.borrow_mut().push(id.to_owned());
        AssetState::Loading
    }

    fn version(&self) -> u64 {
        self.version.get()
    }
}

/// An id or a code from outside made safe to show and cut.
fn shown(text: &str) -> String {
    identifier(text, MAX_SHOWN, 4 * MAX_SHOWN)
}
