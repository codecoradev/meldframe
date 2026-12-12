//! The host half of the images: it asks for the bytes of the assets the scene names, hands them to the toolkit's decoder with every
//! limit this client puts on an image, and settles each result in [`LoadedAssets`], which the painter reads. It fetches nothing
//! itself (a shell carries out what [`ImageHost::pump_at`] asks for and answers with [`ImageHost::bytes`], [`ImageHost::missing`] or
//! [`ImageHost::failed`]) and decides nothing about how an image is drawn.
//!
//! What it holds an image to, in the order it checks, so that a hostile file is stopped at the cheapest line:
//!
//! 1. only an asset id is asked for at all (`LoadedAssets`), and at most [`MAX_IN_FLIGHT`] requests, queued and decoding images exist at
//!    once, so a file with thousands of image fills makes a few requests at a time, **the ones on the screen first**;
//! 2. the bytes are read by their magic number, never by a name or type ([`crate::probe`]): PNG, JPEG, WebP and GIF only, a header that
//!    claims no size or more than [`crate::probe::MAX_SIDE`] a side or [`crate::probe::MAX_SOURCE_PIXELS`] in all is refused before any
//!    decoder sees it;
//! 3. what may stay decoded is bounded: [`MAX_ALIVE`] images and [`MAX_ALIVE_PIXELS`] decoded pixels at once, counted from the size each
//!    image is decoded to (at most [`DECODE_SIDE`] on its longest side), **and what is on the screen has the room first**: an image that
//!    is on the screen and does not fit lets go of decoded images that are off it (the largest first), and one that is off the screen
//!    never takes the place of one that is on it. What stays out is asked for again as soon as there is room (see "What is asked again");
//! 4. the decoders: the toolkit decodes a file **at its full size** and scales it down afterwards (read in its source: on a computer
//!    `decode_scaled` makes the whole RGBA image, `maybe_downsample_rgba` the small one and the mip levels the third; on the web the
//!    browser hands the whole image over and the page holds it and its scaled copy), so the peak of a decoder is not in the count of
//!    point 3: it is up to [`DECODE_PEAK_BYTES_PER_PIXEL`] bytes for each pixel the file's header claims (a 16 bit image with an alpha
//!    channel, an 8 bit RGB image and its RGBA copy at once). The host therefore starts a decode only while the pixels of the files being
//!    decoded stay within [`MAX_DECODING_SOURCE_PIXELS`] (one file as big as the header allows, or several smaller ones), at most
//!    [`MAX_DECODING`] at a time (one on the web, where a PNG is decoded on the page's own thread), so the peak is bounded by that
//!    figure and not by the number of files; the encoded bytes of the files waiting are at most [`MAX_IN_FLIGHT`] times the limit of an
//!    upload (10 MiB), twice for the moment the toolkit copies them;
//! 5. a file the decoder cannot read (cut short, wrong data behind a good header, a bomb) is `undecodable`; the toolkit decodes on its
//!    own threads and never in a frame, and a decoder that panics is caught by it.
//!
//! What the scene stops naming is let go ([`ImageHost::pump_at`]). A decoder that is already working on it is **not** stopped (the toolkit's
//! job holds the image, so dropping the handle cancels nothing on a computer; on the web it cancels only a decode that has not begun):
//! the host keeps the handle, and the decoder's place, its pixels and its memory stay counted until the job ends.
//!
//! # What is asked again
//!
//! A refusal that can pass is not for ever. An answer that did not come ([`UNAVAILABLE`]: no network, a server error) is asked again
//! after [`RETRY_DELAYS_MS`] (three times, then it stays failed until the file is loaded again). An image that did not fit
//! ([`TOO_MANY`]) is asked again when it would, in the order of what is on the screen. What cannot change is final: a file that is not an
//! image, too big, cut short or not decodable, an asset the server does not have, an answer that is too long. The time is the shell's
//! (`pump_at` is given it), so the host reads no clock and a test moves it by hand.
//!
//! # What is on the screen
//!
//! The host reads the camera and the size of the canvas from the app layer and the world rectangle of each box that has an image; it
//! works the set out again only when the scene or the camera moves, and acts only when that set differs. A pan changes nothing in the
//! scene: the scene is built again when an image arrives or is let go, as it is for any asset, never for a camera move.

use crate::assets::LoadedAssets;
use crate::probe::{self, Probe};
use meldframe_app::App;
use rune::image::Image;
use rune::{ImageCache, Waker};
use std::cell::{Cell, RefCell};
use std::collections::{BTreeMap, BTreeSet, VecDeque};
use std::rc::Rc;
use std::sync::Arc;

mod room;
mod view;

use view::View;

/// How many images are asked for, queued or decoding at once.
pub const MAX_IN_FLIGHT: usize = 4;
/// How many decoders work at once: two on a computer, one in the browser (where a PNG is decoded on the page's own thread and the
/// browser holds the whole image while it decodes any other).
pub const MAX_DECODING: usize = if cfg!(target_arch = "wasm32") { 1 } else { 2 };
/// How many pixels the files being decoded may claim in all, by their headers: one file as big as a header may say
/// ([`crate::probe::MAX_SOURCE_PIXELS`]), or several smaller ones. A decoder holds more than the image it makes while it works
/// ([`DECODE_PEAK_BYTES_PER_PIXEL`]), which the count of [`MAX_ALIVE_PIXELS`] does not see; this is the bound of that peak.
pub const MAX_DECODING_SOURCE_PIXELS: u64 = probe::MAX_SOURCE_PIXELS;
/// The most bytes a decoder holds for each pixel its file's header claims, at one moment: an 8 bit RGB image and its RGBA copy are 7, a
/// 16 bit image with an alpha channel and its RGBA copy 12 (read in the toolkit's source, not measured). The peak of the decoders is
/// at most this times [`MAX_DECODING_SOURCE_PIXELS`]: 288 MiB for the 24 million pixels.
pub const DECODE_PEAK_BYTES_PER_PIXEL: u64 = 12;
/// How many images may be decoded or decoding at once.
pub const MAX_ALIVE: usize = 64;
/// How many decoded pixels may be held at once, counted from the size each image is decoded to: 32 million, 128 MiB at four bytes a
/// pixel before the toolkit's mip levels.
pub const MAX_ALIVE_PIXELS: u64 = 32_000_000;
/// The longest side an image is decoded to, in pixels. A bigger one is scaled down while it decodes and drawn from that, so a photograph
/// zoomed in far enough shows its decoded pixels, not its file's.
pub const DECODE_SIDE: u32 = 2048;

/// The code of an image that did not fit in [`MAX_ALIVE`] or [`MAX_ALIVE_PIXELS`] (and is asked for again when there is room).
pub const TOO_MANY: &str = "too_many_images";
/// The code of an image the decoder could not read.
pub const UNDECODABLE: &str = "undecodable";
/// The code of an answer that did not come (the network's, the server's): the one code of a failed request that is asked for again.
/// It is the same word as `meldframe_net_core::UNAVAILABLE`, which this crate does not depend on (a test of the shell holds them equal).
pub const UNAVAILABLE: &str = "unavailable";
/// How long to wait before each new ask of an asset whose answer did not come, in milliseconds: three more tries, after 2, 8 and 30
/// seconds, and then it stays failed until the file is loaded again.
pub const RETRY_DELAYS_MS: [u64; 3] = [2_000, 8_000, 30_000];

/// An image being decoded: the toolkit's handle, until it says it is ready or failed.
struct Decoding {
    id: String,
    image: Image,
    /// The pixels the file's header claims, and the pixels it is decoded to.
    source: u64,
    decoded: u64,
    /// The scene no longer names it: the handle is kept only until the job ends, and its decoded size counts against the limits.
    abandoned: bool,
}

/// Bytes that passed the header and wait for a decoder.
struct Queued {
    id: String,
    bytes: Vec<u8>,
    source: u64,
    decoded: u64,
}

/// An asset the scene names that the host neither holds nor has asked for.
#[derive(Debug, Clone, Copy)]
struct Want {
    /// The order it was wanted in.
    seq: u64,
    /// Not before this time, in milliseconds on the shell's clock (an answer that did not come waits).
    not_before: u64,
    /// The pixels it holds once decoded, when it was seen already (it is not asked for again until it fits).
    pixels: Option<u64>,
}

/// The images of one file, from the ids its scene names to the pixels the painter draws.
pub struct ImageHost {
    assets: Rc<LoadedAssets>,
    wake: RefCell<Option<Waker>>,
    cache: RefCell<Option<ImageCache>>,
    /// Asked of the shell, nothing back yet.
    asked: RefCell<BTreeSet<String>>,
    /// Named by the scene and not asked: there was no free place, no room, or it is not yet time.
    waiting: RefCell<BTreeMap<String, Want>>,
    /// How many times the answer of an asset did not come, until it does.
    attempts: RefCell<BTreeMap<String, usize>>,
    /// The bytes are here and passed the header; no decoder is free.
    queued: RefCell<VecDeque<Queued>>,
    decoding: RefCell<Vec<Decoding>>,
    /// The decoded pixels each image holds or will hold, for those decoded or decoding that the scene names.
    alive: RefCell<BTreeMap<String, u64>>,
    view: RefCell<View>,
    now: Cell<u64>,
    seq: Cell<u64>,
}

impl std::fmt::Debug for ImageHost {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("ImageHost")
            .field("asked", &self.asked.borrow().len())
            .field("waiting", &self.waiting.borrow().len())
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
            attempts: RefCell::default(),
            queued: RefCell::default(),
            decoding: RefCell::default(),
            alive: RefCell::default(),
            view: RefCell::default(),
            now: Cell::new(0),
            seq: Cell::new(0),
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

    /// [`ImageHost::pump_at`] at the time of the last call (0 before the first): for a caller that has no clock and no retry to wait
    /// for.
    pub fn pump(&self, app: &App) -> Vec<String> {
        self.pump_at(app, self.now.get())
    }

    /// Ask for the images the scene names, let go of what it no longer names, and say which assets the shell is to fetch now: none
    /// while [`MAX_IN_FLIGHT`] are out, so a scene with many image fills is read a few at a time, and the ones on the screen first.
    /// `now_ms` is the shell's clock in milliseconds (any steady one: only the differences count); an answer that did not come is asked
    /// for again when [`ImageHost::next_due`] says. Called once for each frame by the shell's `poll`; a scene and a camera that did not
    /// change and nothing waiting cost a comparison.
    pub fn pump_at(&self, app: &App, now_ms: u64) -> Vec<String> {
        self.now.set(now_ms);
        self.read_scene(app);
        self.read_camera(app);
        for id in self.assets.take_wanted() {
            self.want(&id, 0, None);
        }
        let mut out = Vec::new();
        while self.in_flight() < MAX_IN_FLIGHT {
            let Some(id) = self.next_to_ask() else {
                break;
            };
            self.waiting.borrow_mut().remove(&id);
            self.assets.reloading(&id);
            self.asked.borrow_mut().insert(id.clone());
            out.push(id);
        }
        out
    }

    /// When the host next has something to do on its own, in the shell's milliseconds: the soonest time an asset that is waiting to be
    /// asked for again may be. `None` when no asset waits for a time. A shell asks its window for a frame then.
    pub fn next_due(&self) -> Option<u64> {
        let now = self.now.get();
        self.waiting
            .borrow()
            .values()
            .map(|w| w.not_before)
            .filter(|t| *t > now)
            .min()
    }

    /// The bytes of an asset the shell asked for. They are read by their header and, when they pass and there is room, queued for a
    /// decoder; the asset is settled by [`ImageHost::settle`] (ready or failed) or at once (refused). An image that does not fit stays
    /// out and is asked for again when there is room. Bytes nobody asked for, or of an asset the scene no longer names, are dropped.
    pub fn bytes(&self, id: &str, bytes: Vec<u8>) {
        if !self.asked.borrow_mut().remove(id) || !self.view.borrow().named.contains(id) {
            return;
        }
        self.attempts.borrow_mut().remove(id);
        let probed = match probe::probe(&bytes) {
            Ok(p) => p,
            Err(code) => return self.assets.failed(id, code),
        };
        let (source, decoded) = (probed.pixels(), decoded_pixels(&probed));
        let plan = {
            let view = self.view.borrow();
            self.room_for(&view, decoded, view.visible.contains(id))
        };
        let Some(evict) = plan else {
            // Not now: it is asked for again when it would fit. Until then the node shows its fill.
            self.want(id, 0, Some(decoded));
            return self.assets.failed(id, TOO_MANY);
        };
        for victim in evict {
            self.evict(&victim);
        }
        self.alive.borrow_mut().insert(id.to_owned(), decoded);
        self.queued.borrow_mut().push_back(Queued {
            id: id.to_owned(),
            bytes,
            source,
            decoded,
        });
        self.start_decoders();
    }

    /// The server has no asset of that id: the node keeps its fill.
    pub fn missing(&self, id: &str, code: &str) {
        if self.asked.borrow_mut().remove(id) {
            self.attempts.borrow_mut().remove(id);
            self.assets.missing(id, code);
        }
    }

    /// The bytes of an asset could not be had: the node keeps its fill. An answer that did not come ([`UNAVAILABLE`]) is asked for again
    /// after [`RETRY_DELAYS_MS`] and the asset is loading until then; any other code is final.
    pub fn failed(&self, id: &str, code: &str) {
        if !self.asked.borrow_mut().remove(id) || !self.view.borrow().named.contains(id) {
            return;
        }
        if code == UNAVAILABLE {
            let tries = {
                let mut attempts = self.attempts.borrow_mut();
                let tries = attempts.entry(id.to_owned()).or_default();
                *tries += 1;
                *tries
            };
            if let Some(wait) = RETRY_DELAYS_MS.get(tries - 1) {
                return self.want(id, self.now.get().saturating_add(*wait), None);
            }
        }
        self.attempts.borrow_mut().remove(id);
        self.assets.failed(id, code);
    }

    /// Take what the decoders have finished: an image that decoded is ready to draw, one that did not is failed. True when any asset
    /// changed state, so the scene is built again.
    pub fn settle(&self) -> bool {
        let mut changed = false;
        let mut done = Vec::new();
        self.decoding.borrow_mut().retain(|d| {
            let failed = d.image.error().is_some();
            if !failed && !d.image.is_ready() {
                return true;
            }
            if !d.abandoned {
                done.push((d.id.clone(), (!failed).then(|| d.image.pixels().clone())));
            }
            false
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

    /// How many decoders have a job now, the ones for images the scene stopped naming included (they run to the end).
    pub fn decoders(&self) -> usize {
        self.decoding.borrow().len()
    }

    /// The ids asked of the shell whose answer has not come: a test that stands in for the network reads them.
    pub fn asked(&self) -> Vec<String> {
        self.asked.borrow().iter().cloned().collect()
    }

    /// The ids the scene names that wait to be asked for (for a time, or for room).
    pub fn waiting(&self) -> Vec<String> {
        self.waiting.borrow().keys().cloned().collect()
    }

    /// How many images are decoded or decoding now, that the scene names.
    pub fn alive(&self) -> usize {
        self.alive.borrow().len()
    }

    fn in_flight(&self) -> usize {
        self.asked.borrow().len() + self.queued.borrow().len() + self.decoding.borrow().len()
    }

    fn want(&self, id: &str, not_before: u64, pixels: Option<u64>) {
        self.seq.set(self.seq.get() + 1);
        self.waiting.borrow_mut().insert(
            id.to_owned(),
            Want {
                seq: self.seq.get(),
                not_before,
                pixels,
            },
        );
    }
    fn start_decoders(&self) {
        loop {
            if self.decoding.borrow().len() >= MAX_DECODING {
                return;
            }
            let running: u64 = self.decoding.borrow().iter().map(|d| d.source).sum();
            let next = {
                let view = self.view.borrow();
                let queued = self.queued.borrow();
                // What fits within the pixels of the decoders at work (one file alone always does), the ones on the screen first.
                let fits =
                    |q: &Queued| running == 0 || running + q.source <= MAX_DECODING_SOURCE_PIXELS;
                queued
                    .iter()
                    .position(|q| fits(q) && view.visible.contains(&q.id))
                    .or_else(|| queued.iter().position(fits))
            };
            let Some(next) = next else {
                return;
            };
            let Some(q) = self.queued.borrow_mut().remove(next) else {
                return;
            };
            let image = self.with_cache(|cache| {
                cache.load_scaled(Arc::<[u8]>::from(q.bytes), DECODE_SIDE as f32, 1.0)
            });
            self.decoding.borrow_mut().push(Decoding {
                id: q.id,
                image,
                source: q.source,
                decoded: q.decoded,
                abandoned: false,
            });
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
