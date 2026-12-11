//! The cache of the scene's canvas element: the element is built for one `App::scene_epoch`, one state of the assets and one set of
//! texts that are drawn (the level of detail of `lod`), and handed on until one of them moves.

use crate::lod::{min_font, omitted, text_sizes};
use crate::tree::scene;
use canvas_images_rune::{Assets, NoAssets};
use meldframe_app::App;
use rune::El;
use std::cell::{Cell, RefCell};
use std::rc::Rc;

/// The canvas element of the scene for the epoch it was built at. A Rune `El` shares its shape when it is cloned, so handing
/// it on costs the clone of an element and never a copy of the shape; the only deep copy is the one the build makes. A scene
/// whose boxes need elements of their own (a gradient, an image, shadows, a clip, a text) holds those too, and a clone of them costs
/// an element for each such box.
pub struct SceneShape {
    held: RefCell<Option<Held>>,
    builds: Cell<u64>,
    assets: Rc<dyn Assets>,
}

/// The element and what it was built for.
struct Held {
    epoch: u64,
    version: u64,
    /// The distinct font sizes of the scene's texts, least first, and how many of them the element leaves out.
    sizes: Vec<f64>,
    omitted: usize,
    el: El,
}

impl Default for SceneShape {
    fn default() -> Self {
        SceneShape::with_assets(Rc::new(NoAssets))
    }
}

impl std::fmt::Debug for SceneShape {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("SceneShape")
            .field("epoch", &self.epoch())
            .field("builds", &self.builds())
            .finish()
    }
}

impl SceneShape {
    /// A cache whose scenes read their images from `assets`: an image fill is drawn once its asset is ready.
    pub fn with_assets(assets: Rc<dyn Assets>) -> Self {
        SceneShape {
            held: RefCell::new(None),
            builds: Cell::new(0),
            assets,
        }
    }

    /// The canvas element for the app's current scene. It is built again only when `App::scene_epoch` is not the one the held
    /// element was built at, an asset changed state (`Assets::version`), or the zoom has crossed a font size of the scene's texts
    /// (the texts that would be a few pixels high are not drawn, `lod`), so a view that runs for another reason (a hover, a
    /// button, a pan, a zoom that crosses no size) costs a few comparisons and a clone of the element.
    pub fn element(&self, app: &App) -> El {
        let (epoch, version) = (app.scene_epoch(), self.assets.version());
        let min = min_font(app.state().camera.zoom);
        if let Some(h) = &*self.held.borrow()
            && h.epoch == epoch
            && h.version == version
            && omitted(&h.sizes, min) == h.omitted
        {
            return h.el.clone();
        }
        let (el, sizes) =
            app.with_scene(|_, boxes| (scene(boxes, &*self.assets, min), text_sizes(boxes)));
        self.builds.set(self.builds.get() + 1);
        let left_out = omitted(&sizes, min);
        *self.held.borrow_mut() = Some(Held {
            epoch,
            version,
            sizes,
            omitted: left_out,
            el: el.clone(),
        });
        el
    }

    /// The epoch of the held element, none before the first build.
    pub fn epoch(&self) -> Option<u64> {
        self.held.borrow().as_ref().map(|h| h.epoch)
    }

    /// How many times the shape was built.
    pub fn builds(&self) -> u64 {
        self.builds.get()
    }
}
