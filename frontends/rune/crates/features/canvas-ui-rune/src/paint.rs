//! The painter of the scene: the boxes of the app layer as one Rune shape, in world units (fills with their alpha and corner
//! radius, borders, the opacity of a box and of the boxes above it). A shape holds flat colours only, so a gradient, an image, a
//! shadow and a clip are not in it: they are elements (`tree`, `rich`), and the shape is what is left of the boxes without them.

use meldframe_protocol::BorderPosition;
use meldframe_render::{Paint, PaintedBox, world_rects};
use rune::color::{Color, srgb_decode};
use rune::shape::{Path, Shape};
use std::collections::HashMap;

/// The boxes of a scene as one shape, back to front, in one pass. A box is drawn at its world rectangle
/// (`meldframe_render::world_rects`) with the opacity of its own and of every box above it multiplied; a box whose id an
/// earlier box has is not drawn, as the hit rule never finds it. Only the flat parts are in it: the fill and the border (the
/// gradient, the image, the shadows and the clip of a box are elements, see [`crate::SceneShape`]).
pub fn paint(boxes: &[PaintedBox]) -> Shape {
    let rects = world_rects(boxes);
    let faded = opacities(boxes, &rects);
    let mut shape = Shape::new();
    for ((b, placed), opacity) in boxes.iter().zip(&rects).zip(faded) {
        let Some(r) = placed else { continue };
        shape = border(fill(shape, b, (r.x, r.y), opacity), b, (r.x, r.y), opacity);
    }
    shape
}

/// The opacity each box is drawn at: its own multiplied by the boxes above it (its parent's already is). 1 for a box that is not
/// drawn (a repeated id), which nothing reads.
pub(crate) fn opacities(
    boxes: &[PaintedBox],
    rects: &[Option<meldframe_camera::Rect>],
) -> Vec<f64> {
    let mut faded: HashMap<&str, f64> = HashMap::with_capacity(boxes.len());
    boxes
        .iter()
        .zip(rects)
        .map(|(b, placed)| {
            if placed.is_none() {
                return 1.0;
            }
            let above = b
                .parent
                .as_deref()
                .and_then(|p| faded.get(p))
                .copied()
                .unwrap_or(1.0);
            let opacity = above * b.opacity;
            faded.insert(b.id.as_str(), opacity);
            opacity
        })
        .collect()
}

/// The fill of a box at `(bx, by)`, with its own alpha times `opacity`.
pub(crate) fn fill(shape: Shape, b: &PaintedBox, (bx, by): (f64, f64), opacity: f64) -> Shape {
    // The fill of a text is the colour of its glyphs, which are an element (`rich::text_box`), never a block under them.
    if b.paint == Paint::Text {
        return shape;
    }
    match b.painted_fill() {
        Some((rgb, alpha)) => shape.fill_path(
            &rounded(bx, by, b.w, b.h, b.radius),
            colour(rgb, (opacity * alpha) as f32),
        ),
        None => shape,
    }
}

/// The border of a box at `(bx, by)`, none for a box with none.
pub(crate) fn border(shape: Shape, b: &PaintedBox, (bx, by): (f64, f64), opacity: f64) -> Shape {
    let Some(border) = b.border else { return shape };
    let grow = match border.position {
        BorderPosition::Inside => -border.width / 2.0,
        BorderPosition::Center => 0.0,
        BorderPosition::Outside => border.width / 2.0,
    };
    let (x, y, w, h) = (bx - grow, by - grow, b.w + 2.0 * grow, b.h + 2.0 * grow);
    let ring = rounded(x, y, w, h, b.radius + grow);
    let line = colour(border.color, (opacity * border.alpha) as f32);
    shape.stroke_path(&ring, border.width as f32, rune::shape::LineCap::Butt, line)
}

/// `0xRRGGBB` and an alpha as a Rune colour (linear light, straight alpha).
pub(crate) fn colour(rgb: u32, alpha: f32) -> Color {
    let channel = |shift: u32| srgb_decode(((rgb >> shift) & 0xff) as f32 / 255.0);
    Color {
        r: channel(16),
        g: channel(8),
        b: channel(0),
        a: alpha,
    }
}

/// A rectangle with rounded corners as a closed path. A radius larger than half a side is cut to it.
fn rounded(x: f64, y: f64, w: f64, h: f64, radius: f64) -> Path {
    let r = radius.clamp(0.0, (w.min(h) / 2.0).max(0.0));
    let (x0, y0, x1, y1) = (x as f32, y as f32, (x + w) as f32, (y + h) as f32);
    if r <= 0.0 {
        return Path::new().polygon([[x0, y0], [x1, y0], [x1, y1], [x0, y1]]);
    }
    // A quarter circle as one cubic, with the usual handle length.
    let (r, k) = (r as f32, r as f32 * (1.0 - KAPPA));
    Path::new()
        .move_to([x0 + r, y0])
        .line_to([x1 - r, y0])
        .cubic_to([x1 - k, y0], [x1, y0 + k], [x1, y0 + r])
        .line_to([x1, y1 - r])
        .cubic_to([x1, y1 - k], [x1 - k, y1], [x1 - r, y1])
        .line_to([x0 + r, y1])
        .cubic_to([x0 + k, y1], [x0, y1 - k], [x0, y1 - r])
        .line_to([x0, y0 + r])
        .cubic_to([x0, y0 + k], [x0 + k, y0], [x0 + r, y0])
        .close()
}

/// The handle length of a cubic that draws a quarter circle, as a fraction of the radius.
const KAPPA: f32 = 0.552_284_8;
