//! The images of image fills, as the canvas sees them: what each asset is right now (not asked yet, loading, decoded, not in the
//! workspace, or failed), kept by the host and read by the painter. The painter decides nothing about an asset and fetches
//! nothing: a host that has a way to load bytes (an `os` crate, once there is one) asks [`LoadedAssets::take_wanted`] which ids the
//! scene wants, decodes them and settles each with [`LoadedAssets::ready`], [`LoadedAssets::missing`] or [`LoadedAssets::failed`].
//!
//! The states are those of the web client's cache (`packages/web-assets`): `loading`, `ready`, `missing` (the server says the
//! asset is not there: `asset_not_found`) and `failed` (anything else). Only a ready image is drawn; until then, and for a
//! missing or a failed one, the node shows its fill and its gradient, as the web canvas does (`apps/web/src/canvas/stage.ts`,
//! `updateBody`), and the web editor says it once ([`LoadedAssets::problems`] gives the ids and codes; saying it is the shell's).

use rune::Pixels;
use std::cell::{Cell, RefCell};
use std::collections::BTreeMap;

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
#[derive(Debug, Default)]
pub struct LoadedAssets {
    states: RefCell<BTreeMap<String, AssetState>>,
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

    /// The server has no asset of that id.
    pub fn missing(&self, id: &str, code: &str) {
        self.settle(id, AssetState::Missing(code.to_owned()));
    }

    /// The asset could not be loaded or decoded.
    pub fn failed(&self, id: &str, code: &str) {
        self.settle(id, AssetState::Failed(code.to_owned()));
    }

    /// The ids the scene asked for that nobody has settled or been handed yet, once each, in the order they were asked.
    pub fn take_wanted(&self) -> Vec<String> {
        std::mem::take(&mut *self.wanted.borrow_mut())
    }

    /// The ids that are missing or failed, with their codes, by id: what the shell says once for each.
    pub fn problems(&self) -> Vec<(String, String)> {
        self.states
            .borrow()
            .iter()
            .filter_map(|(id, s)| match s {
                AssetState::Missing(code) | AssetState::Failed(code) => {
                    Some((id.clone(), code.clone()))
                }
                _ => None,
            })
            .collect()
    }

    fn settle(&self, id: &str, state: AssetState) {
        self.states.borrow_mut().insert(id.to_owned(), state);
        self.version.set(self.version.get() + 1);
    }
}

impl Assets for LoadedAssets {
    fn state(&self, id: &str) -> AssetState {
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
