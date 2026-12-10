//! The host half of the images: it asks for the bytes of the assets the scene names, hands them to the toolkit's decoder with every
//! limit this client puts on an image, and settles each result in [`LoadedAssets`], which the painter reads. It fetches nothing
//! itself (a shell has the network: it carries out [`ImageHost::requests`] and answers with [`ImageHost::bytes`], [`ImageHost::missing`]
//! or [`ImageHost::failed`]) and decides nothing about how an image is drawn.
//!
//! What it holds an image to, in the order it checks, so that a hostile file is stopped at the cheapest line:
//!
//! 1. only an asset id is asked for at all (`LoadedAssets`), and at most [`MAX_IN_FLIGHT`] requests, queued and decoding images exist at
//!    once, so a file with thousands of image fills makes a few requests at a time;
//! 2. the bytes are read by their magic number, never by a name or type ([`crate::probe`]): PNG, JPEG, WebP and GIF only, a header that
//!    claims no size or more than [`crate::probe::MAX_SIDE`] a side or [`crate::probe::MAX_SOURCE_PIXELS`] in all is refused before any
//!    decoder sees it;
//! 3. what may stay decoded is bounded: [`MAX_ALIVE`] images and [`MAX_ALIVE_PIXELS`] decoded pixels at once (an image over either is
//!    refused as `too_many_images`; it keeps its fill), and an image is decoded to at most [`DECODE_SIDE`] pixels on its longest side
//!    (the toolkit decodes it at that size, so a 24 million pixel photograph is held as about four million);
//! 4. at most [`MAX_DECODING`] decoders work at once, which bounds the memory a decoder holds while it works;
//! 5. a file the decoder cannot read (cut short, wrong data behind a good header, a bomb) is `undecodable`; the toolkit decodes on its
//!    own threads and never in a frame, and a decoder that panics is caught by it.
//!
//! What the scene stops naming is let go ([`ImageHost::pump`]), so an editing session that replaces many images does not fill the
//! limits with images nobody draws.

use crate::assets::{Assets, LoadedAssets};
use crate::probe::{self, Probe};
use meldframe_app::App;
use rune::image::Image;
use rune::{ImageCache, Waker};
use std::cell::{Cell, RefCell};
use std::collections::{BTreeMap, BTreeSet, VecDeque};
use std::rc::Rc;
use std::sync::Arc;

/// How many images are asked for, queued or decoding at once.
pub const MAX_IN_FLIGHT: usize = 4;
/// How many decoders work at once.
pub const MAX_DECODING: usize = 2;
/// How many images may be decoded or decoding at once.
pub const MAX_ALIVE: usize = 64;
/// How many decoded pixels may be held at once, counted from the size each image is decoded to: 32 million, 128 MiB at four bytes a
/// pixel before the toolkit's mip levels.
pub const MAX_ALIVE_PIXELS: u64 = 32_000_000;
/// The longest side an image is decoded to, in pixels. A bigger one is scaled down while it decodes and drawn from that, so a photograph
/// zoomed in far enough shows its decoded pixels, not its file's.
pub const DECODE_SIDE: u32 = 2048;

/// The code of an image refused because [`MAX_ALIVE`] or [`MAX_ALIVE_PIXELS`] would be passed.
pub const TOO_MANY: &str = "too_many_images";
/// The code of an image the decoder could not read.
pub const UNDECODABLE: &str = "undecodable";

/// An image being decoded: the toolkit's handle, until it says it is ready or failed.
struct Decoding {
    id: String,
    image: Image,
}

/// The images of one file, from the ids its scene names to the pixels the painter draws.
pub struct ImageHost {
    assets: Rc<LoadedAssets>,
    wake: RefCell<Option<Waker>>,
    cache: RefCell<Option<ImageCache>>,
    /// Asked of the shell, nothing back yet.
    asked: RefCell<BTreeSet<String>>,
    /// Named by the scene and not asked yet: there was no free place.
    waiting: RefCell<VecDeque<String>>,
    /// The bytes are here and passed the header; no decoder is free.
    queued: RefCell<VecDeque<(String, Vec<u8>)>>,
    decoding: RefCell<Vec<Decoding>>,
    /// The decoded pixels each image holds or will hold, for those decoded or decoding.
    alive: RefCell<BTreeMap<String, u64>>,
    /// The scene epoch the unused assets were last let go at.
    released_at: Cell<Option<u64>>,
}

impl std::fmt::Debug for ImageHost {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("ImageHost")
            .field("asked", &self.asked.borrow().len())
            .field("queued", &self.queued.borrow().len())
            .field("decoding", &self.decoding.borrow().len())
            .field("alive", &self.alive.borrow().len())
            .finish()
    }
}

impl Default for ImageHost {
    fn default() -> Self {
        ImageHost {
            assets: Rc::new(LoadedAssets::default()),
            wake: RefCell::new(None),
            cache: RefCell::new(None),
            asked: RefCell::default(),
            waiting: RefCell::default(),
            queued: RefCell::default(),
            decoding: RefCell::default(),
            alive: RefCell::default(),
            released_at: Cell::new(None),
        }
    }
}

impl ImageHost {
    /// A host with no waker: a decoder that finishes asks nobody for a frame, so a caller polls [`ImageHost::settle`] (a test does; a
    /// window gets its frames from the waker of [`ImageHost::set_waker`]).
    pub fn new() -> ImageHost {
        ImageHost::default()
    }

    /// The assets the painter reads: hand this to `SceneShape::with_assets` of the canvas.
    pub fn assets(&self) -> Rc<LoadedAssets> {
        self.assets.clone()
    }

    /// The function the toolkit calls, from the thread that finished it, when a decoder is done: it asks the window for a frame, in
    /// which the shell calls [`ImageHost::settle`]. It takes effect for the images decoded after this call.
    pub fn set_waker(&self, wake: Waker) {
        *self.wake.borrow_mut() = Some(wake);
        *self.cache.borrow_mut() = None;
    }

    /// The waker last set, for a host of the same window made again.
    pub fn waker(&self) -> Option<Waker> {
        self.wake.borrow().clone()
    }

    /// Ask for the images the scene names, let go of what it no longer names, and say which assets the shell is to fetch now: none
    /// while [`MAX_IN_FLIGHT`] are out, so a scene with many image fills is read a few at a time. Called once for each frame by
    /// the shell's `poll`; a scene that did not change and has nothing waiting costs a comparison.
    pub fn pump(&self, app: &App) -> Vec<String> {
        if self.released_at.get() != Some(app.scene_epoch()) {
            self.released_at.set(Some(app.scene_epoch()));
            let named = app.with_scene(|_, boxes| {
                boxes
                    .iter()
                    .filter_map(|b| b.image.as_ref().map(|i| i.asset_id.clone()))
                    .collect::<BTreeSet<_>>()
            });
            // The first ask for an asset is the read of its state, as the painter makes it.
            for id in &named {
                let _ = self.assets.state(id);
            }
            self.release(&named);
        }
        self.waiting.borrow_mut().extend(self.assets.take_wanted());
        let mut out = Vec::new();
        while self.in_flight() < MAX_IN_FLIGHT {
            let Some(id) = self.waiting.borrow_mut().pop_front() else {
                break;
            };
            self.asked.borrow_mut().insert(id.clone());
            out.push(id);
        }
        out
    }

    /// The bytes of an asset the shell asked for. They are read by their header and, when they pass, queued for a decoder; the
    /// asset is settled by [`ImageHost::settle`] (ready or failed) or at once (refused). Bytes nobody asked for are dropped.
    pub fn bytes(&self, id: &str, bytes: Vec<u8>) {
        if !self.asked.borrow_mut().remove(id) {
            return;
        }
        let probed = match probe::probe(&bytes) {
            Ok(p) => p,
            Err(code) => return self.assets.failed(id, code),
        };
        let pixels = decoded_pixels(&probed);
        let (count, held) = {
            let alive = self.alive.borrow();
            (alive.len(), alive.values().sum::<u64>())
        };
        if count >= MAX_ALIVE || held + pixels > MAX_ALIVE_PIXELS {
            return self.assets.failed(id, TOO_MANY);
        }
        self.alive.borrow_mut().insert(id.to_owned(), pixels);
        self.queued.borrow_mut().push_back((id.to_owned(), bytes));
        self.start_decoders();
    }

    /// The server has no asset of that id: the node keeps its fill.
    pub fn missing(&self, id: &str, code: &str) {
        if self.asked.borrow_mut().remove(id) {
            self.assets.missing(id, code);
        }
    }

    /// The bytes of an asset could not be had: the node keeps its fill.
    pub fn failed(&self, id: &str, code: &str) {
        if self.asked.borrow_mut().remove(id) {
            self.assets.failed(id, code);
        }
    }

    /// Take what the decoders have finished: an image that decoded is ready to draw, one that did not is failed. True when any asset
    /// changed state, so the scene is built again.
    pub fn settle(&self) -> bool {
        let mut changed = false;
        let mut done = Vec::new();
        self.decoding.borrow_mut().retain(|d| {
            if d.image.error().is_some() {
                done.push((d.id.clone(), None));
                false
            } else if d.image.is_ready() {
                done.push((d.id.clone(), Some(d.image.pixels().clone())));
                false
            } else {
                true
            }
        });
        for (id, result) in done {
            changed = true;
            match result {
                Some(pixels) => self.assets.decoded(&id, pixels),
                None => {
                    self.alive.borrow_mut().remove(&id);
                    self.assets.failed(&id, UNDECODABLE);
                }
            }
        }
        self.start_decoders();
        changed
    }

    /// How many images are queued for a decoder or being decoded: what a caller waits on, apart from the answers of its own requests.
    pub fn decoding(&self) -> usize {
        self.queued.borrow().len() + self.decoding.borrow().len()
    }

    /// The ids asked of the shell whose answer has not come: a test that stands in for the network reads them.
    pub fn asked(&self) -> Vec<String> {
        self.asked.borrow().iter().cloned().collect()
    }

    /// How many images are decoded or decoding now.
    pub fn alive(&self) -> usize {
        self.alive.borrow().len()
    }

    fn in_flight(&self) -> usize {
        self.asked.borrow().len() + self.queued.borrow().len() + self.decoding.borrow().len()
    }

    fn start_decoders(&self) {
        while self.decoding.borrow().len() < MAX_DECODING {
            let Some((id, bytes)) = self.queued.borrow_mut().pop_front() else {
                break;
            };
            let image = self.with_cache(|cache| {
                cache.load_scaled(Arc::<[u8]>::from(bytes), DECODE_SIDE as f32, 1.0)
            });
            self.decoding.borrow_mut().push(Decoding { id, image });
        }
    }

    fn with_cache<R>(&self, f: impl FnOnce(&ImageCache) -> R) -> R {
        let mut cache = self.cache.borrow_mut();
        let cache = cache.get_or_insert_with(|| {
            ImageCache::new(
                self.wake
                    .borrow()
                    .clone()
                    .unwrap_or_else(|| Arc::new(|| {})),
            )
        });
        f(cache)
    }

    /// Let go of everything that is not in `named`: the decoded image, the queued bytes, the decoder's handle and the state of the asset.
    /// A request that is out stays counted until its answer comes (the shell cannot be told to stop it), and its bytes are read when
    /// they do and let go at the next change of the scene.
    fn release(&self, named: &BTreeSet<String>) {
        self.assets.keep_only(named);
        self.alive.borrow_mut().retain(|id, _| named.contains(id));
        self.waiting.borrow_mut().retain(|id| named.contains(id));
        self.queued
            .borrow_mut()
            .retain(|(id, _)| named.contains(id));
        self.decoding.borrow_mut().retain(|d| named.contains(&d.id));
    }
}

/// The pixels an image holds once decoded to at most [`DECODE_SIDE`] on its longest side.
fn decoded_pixels(p: &Probe) -> u64 {
    let longest = p.width.max(p.height);
    if longest <= DECODE_SIDE {
        return p.pixels();
    }
    let scale = f64::from(DECODE_SIDE) / f64::from(longest);
    let w = (f64::from(p.width) * scale).ceil() as u64;
    let h = (f64::from(p.height) * scale).ceil() as u64;
    w * h
}
