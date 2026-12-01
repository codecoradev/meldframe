//! The cache of the scene's canvas element: the element is built for one `App::scene_epoch` and handed on until it moves.

use crate::tree::scene;
use meldframe_app::App;
use rune::El;
use std::cell::{Cell, RefCell};

/// The canvas element of the scene for the epoch it was built at. A Rune `El` shares its shape when it is cloned, so handing
/// it on costs the clone of an element and never a copy of the shape; the only deep copy is the one the build makes. A scene
/// whose boxes need elements of their own (a gradient, shadows, a clip that cuts) holds those too, and a clone of them costs an
/// element for each such box.
#[derive(Default)]
pub struct SceneShape {
    held: RefCell<Option<(u64, El)>>,
    builds: Cell<u64>,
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
    /// The canvas element for the app's current scene. The shape is built again only when `App::scene_epoch` is not the one the
    /// held element was built at, so a view that runs for another reason (a hover, a button) costs a comparison and a clone
    /// of the element.
    pub fn element(&self, app: &App) -> El {
        let epoch = app.scene_epoch();
        if let Some((held, el)) = &*self.held.borrow()
            && *held == epoch
        {
            return el.clone();
        }
        let el = app.with_scene(|_, boxes| scene(boxes));
        self.builds.set(self.builds.get() + 1);
        *self.held.borrow_mut() = Some((epoch, el.clone()));
        el
    }

    /// The epoch of the held element, none before the first build.
    pub fn epoch(&self) -> Option<u64> {
        self.held.borrow().as_ref().map(|(e, _)| *e)
    }

    /// How many times the shape was built.
    pub fn builds(&self) -> u64 {
        self.builds.get()
    }
}
