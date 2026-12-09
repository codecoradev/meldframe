//! What a gesture that goes on shows, from `App::pointer_preview`, the answer of the same decision as the release: the marquee,
//! the nodes that follow the pointer, the insertion line of a drop in a flow, and the box a resize or a draw would leave. This
//! module reads that answer and draws it; which of them there is, and where, is the app layer's.

use crate::look::{self, DRAFT_FILL_ALPHA, INSERTION_THICKNESS, STROKE};
use crate::overlay::{at, on_screen};
use meldframe_app::layout::canvas_overlay::slot_segment;
use meldframe_app::{App, Camera, PointerPreview};
use meldframe_camera::Rect;
use meldframe_ui_rune::bound::Theme;
use rune::El;

/// The parts of the preview, none while nothing is going on: `marquee`; `follow-<id>` for each node that moves with the pointer
/// and `insertion` for the slot of a flow; `resize` and `draw` for the box that would be left.
pub fn elements(app: &App, camera: &Camera, theme: Theme) -> Vec<El> {
    let Some(preview) = app.pointer_preview() else {
        return Vec::new();
    };
    let outline = |key: String, world: &Rect| {
        at(key, &on_screen(camera, world)).border(STROKE, look::selection(theme))
    };
    let tinted = |key: &str, world: &Rect| {
        outline(key.into(), world).fill(look::accent(theme).alpha(DRAFT_FILL_ALPHA))
    };
    match preview {
        PointerPreview::Marquee { rect } => vec![tinted("marquee", &rect)],
        PointerPreview::Resize(p) => vec![tinted("resize", &p.world)],
        PointerPreview::Draw(p) => vec![tinted("draw", &p.world)],
        PointerPreview::Move {
            follow,
            slot,
            dx,
            dy,
        } => {
            let mut parts: Vec<El> = follow
                .iter()
                .filter_map(|id| {
                    let r = app.world_rect(id)?;
                    let moved = Rect {
                        x: r.x + dx,
                        y: r.y + dy,
                        ..r
                    };
                    Some(outline(format!("follow-{id}"), &moved))
                })
                .collect();
            if let Some(slot) = slot {
                parts.push(insertion(camera, &slot.line).fill(look::accent(theme)));
            }
            parts
        }
    }
}

/// The insertion line: the segment the app layer gives (`slot_segment`, zero thick on one axis) made `INSERTION_THICKNESS` thick
/// about its own line.
fn insertion(camera: &Camera, line: &Rect) -> El {
    let (from, to) = slot_segment(camera, line);
    let thick = f64::from(INSERTION_THICKNESS);
    let (w, h) = (to.x - from.x, to.y - from.y);
    let r = Rect {
        x: from.x - (thick - w).max(0.0) / 2.0,
        y: from.y - (thick - h).max(0.0) / 2.0,
        w: w.max(thick),
        h: h.max(thick),
    };
    at("insertion", &r)
}
