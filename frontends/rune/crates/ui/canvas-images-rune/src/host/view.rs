//! What the host reads of the scene and the camera: the assets the scene names, the box of each image, and which of them are on the
//! screen.

use super::ImageHost;
use crate::assets::Assets;
use meldframe_app::App;
use std::collections::BTreeSet;

/// What the host last read of the scene and the camera.
#[derive(Default)]
pub(super) struct View {
    pub(super) epoch: Option<u64>,
    /// The asset and the box of each image fill of the scene.
    pub(super) boxes: Vec<(String, String)>,
    /// The assets the scene names.
    pub(super) named: BTreeSet<String>,
    /// What the visible set was last worked out for: the scene, the camera and the size of the canvas.
    pub(super) key: Option<[u64; 6]>,
    /// The assets whose box is on the screen. With no size for the canvas yet, all of them.
    pub(super) visible: BTreeSet<String>,
}

impl ImageHost {
    /// Read the scene when its epoch moved: the assets it names (the first ask for each is the read of its state, as the painter
    /// makes it) and the box of each image, and let go of what it no longer names.
    pub(super) fn read_scene(&self, app: &App) {
        let epoch = app.scene_epoch();
        if self.view.borrow().epoch == Some(epoch) {
            return;
        }
        let boxes = app.with_scene(|_, boxes| {
            boxes
                .iter()
                .filter_map(|b| b.image.as_ref().map(|i| (i.asset_id.clone(), b.id.clone())))
                .collect::<Vec<_>>()
        });
        let named: BTreeSet<String> = boxes.iter().map(|(a, _)| a.clone()).collect();
        for id in &named {
            let _ = self.assets.state(id);
        }
        {
            let mut view = self.view.borrow_mut();
            view.epoch = Some(epoch);
            view.boxes = boxes;
            view.named = named.clone();
            view.key = None;
        }
        self.release(&named);
    }

    /// Work out which assets are on the screen when the scene, the camera or the canvas changed: a box is on it when its rectangle,
    /// through the camera, meets the canvas. Nothing is known of the canvas before it reports a size, so then every asset counts.
    pub(super) fn read_camera(&self, app: &App) {
        let state = app.state();
        let (c, v) = (&state.camera, &state.viewport);
        let key = [
            app.scene_epoch(),
            c.x.to_bits(),
            c.y.to_bits(),
            c.zoom.to_bits(),
            v.w.to_bits(),
            v.h.to_bits(),
        ];
        let mut view = self.view.borrow_mut();
        if view.key == Some(key) {
            return;
        }
        view.key = Some(key);
        let known = v.w > 0.0 && v.h > 0.0;
        let visible = view
            .boxes
            .iter()
            .filter(|(_, box_id)| {
                !known
                    || app.world_rect(box_id).is_some_and(|r| {
                        let (x, y) = (r.x * c.zoom + c.x, r.y * c.zoom + c.y);
                        x < v.w && y < v.h && x + r.w * c.zoom > 0.0 && y + r.h * c.zoom > 0.0
                    })
            })
            .map(|(asset, _)| asset.clone())
            .collect();
        view.visible = visible;
    }
}
