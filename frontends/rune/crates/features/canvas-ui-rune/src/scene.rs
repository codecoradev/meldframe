//! The cache of the scene's canvas element: the element is built for one `App::scene_epoch` and one state of the assets, and handed
//! on until either moves.

use crate::tree::scene;
use canvas_images_rune::{Assets, NoAssets};
use meldframe_app::App;
use rune::El;
use std::cell::{Cell, RefCell};
use std::rc::Rc;

/// The canvas element of the scene for the epoch it was built at. A Rune `El` shares its shape when it is cloned, so handing
/// it on costs the clone of an element and never a copy of the shape; the only deep copy is the one the build makes. A scene
/// whose boxes need elements of their own (a gradient, an image, shadows, a clip) holds those too, and a clone of them costs
/// an element for each such box.
pub struct SceneShape {
    held: RefCell<Option<((u64, u64), El)>>,
    builds: Cell<u64>,
    assets: Rc<dyn Assets>,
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
    /// element was built at, or an asset changed state (`Assets::version`), so a view that runs for another reason (a hover, a
    /// button, a pan) costs two comparisons and a clone of the element.
    pub fn element(&self, app: &App) -> El {
        let key = (app.scene_epoch(), self.assets.version());
        if let Some((held, el)) = &*self.held.borrow()
            && *held == key
        {
            return el.clone();
        }
        let el = app.with_scene(|_, boxes| scene(boxes, &*self.assets));
        self.builds.set(self.builds.get() + 1);
        *self.held.borrow_mut() = Some((key, el.clone()));
        el
    }

    /// The epoch of the held element, none before the first build.
    pub fn epoch(&self) -> Option<u64> {
        self.held.borrow().as_ref().map(|((e, _), _)| *e)
    }

    /// How many times the shape was built.
    pub fn builds(&self) -> u64 {
        self.builds.get()
    }
}
