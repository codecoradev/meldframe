//! The scene as one element tree, back to front. The boxes that are only a fill and a border go into flat shapes, one for each
//! run of such boxes between two boxes that need an element (`rich`); a box that needs one becomes an element at its world
//! rectangle, so the paint order of the file is the order of the children. A box that clips and has something in it is a
//! parent element: the boxes inside it are its children, placed from its corner, so Rune cuts them at its rounded rectangle.
//!
//! A scene with no such box is the single shape element it always was, so nothing changes for it.

use crate::paint::{self, opacities};
use crate::rich::{self, Needs};
use canvas_images_rune::Assets;
use meldframe_camera::Rect;
use meldframe_render::{PaintedBox, world_rects};
use rune::shape::Shape;
use rune::{El, canvas, el};
use std::collections::HashMap;

/// The scene's element for these boxes, keyed `canvas`. The texts under `min_font` (the level of detail, `lod`) are left out.
pub(crate) fn scene(boxes: &[PaintedBox], assets: &dyn Assets, min_font: f64) -> El {
    let walk = Walk::new(boxes, assets, min_font);
    if !walk.any() {
        return canvas(paint::paint(boxes)).key("canvas").w_full().h_full();
    }
    let mut runs = 0;
    let children = walk.emit(0..boxes.len(), (0.0, 0.0), &mut runs);
    // The texts of the scene are not in the accessibility tree: they are drawn content, a design may hold thousands of them, and
    // the Layers panel is the list of the nodes that a screen reader gets.
    el().key("canvas")
        .w_full()
        .h_full()
        .a11y_hidden()
        .children(children)
}

/// What the walk over the boxes reads: the placement, the opacity and where each box's contents end.
struct Walk<'a> {
    boxes: &'a [PaintedBox],
    rects: Vec<Option<Rect>>,
    opacity: Vec<f64>,
    /// The index after the last box inside box `i` (a box is inside another when the other is its ancestor).
    end: Vec<usize>,
    needs: Vec<Needs>,
    assets: &'a dyn Assets,
}

impl<'a> Walk<'a> {
    fn new(boxes: &'a [PaintedBox], assets: &'a dyn Assets, min_font: f64) -> Self {
        let rects = world_rects(boxes);
        let opacity = opacities(boxes, &rects);
        let end = ends(boxes, &rects);
        let needs = boxes
            .iter()
            .enumerate()
            .map(|(i, b)| {
                let cuts = b.clip && sticks_out(boxes, &rects, i, end[i]);
                rich::needs(b, cuts, assets, min_font)
            })
            .collect();
        Walk {
            boxes,
            rects,
            opacity,
            end,
            needs,
            assets,
        }
    }

    /// Whether any box that is drawn has an element of its own.
    fn any(&self) -> bool {
        self.needs
            .iter()
            .zip(&self.rects)
            .any(|(n, r)| r.is_some() && n.any())
    }

    /// The elements for the boxes of `range`, drawn from `origin` (the world place of the parent element they are in).
    fn emit(&self, range: std::ops::Range<usize>, origin: (f64, f64), runs: &mut usize) -> Vec<El> {
        let mut out = Vec::new();
        let mut run = Shape::new();
        let mut flat = false;
        let mut i = range.start;
        while i < range.end {
            let (Some(world), b, opacity) = (self.rects[i], &self.boxes[i], self.opacity[i]) else {
                i += 1;
                continue;
            };
            let place = (world.x - origin.0, world.y - origin.1);
            let needs = &self.needs[i];
            if !needs.any() {
                run = paint::border(paint::fill(run, b, place, opacity), b, place, opacity);
                flat = true;
                i += 1;
                continue;
            }
            if flat {
                out.push(flat_run(std::mem::take(&mut run), runs));
                flat = false;
            }
            if needs.text {
                out.push(rich::text_box(b, &placed(b, place), opacity));
                i += 1;
                continue;
            }
            let (rect, next) = (
                placed(b, place),
                if needs.clip { self.end[i] } else { i + 1 },
            );
            if needs.shadows {
                out.push(rich::shadows(b, &rect, opacity));
            }
            if needs.body() {
                let inside = if needs.clip {
                    self.emit(i + 1..next.min(range.end), (world.x, world.y), runs)
                } else {
                    Vec::new()
                };
                out.push(rich::body(b, &rect, opacity, self.assets, inside));
            } else {
                // Only shadows: the fill is flat, over them.
                run = paint::fill(run, b, place, opacity);
                flat = true;
            }
            // The border is a stroke over the box and over what it clips.
            if b.border.is_some() {
                run = paint::border(run, b, place, opacity);
                flat = true;
            }
            i = next;
        }
        if flat {
            out.push(flat_run(run, runs));
        }
        out
    }
}

/// A flat run as an element that fills its parent element, in that element's own units.
fn flat_run(shape: Shape, runs: &mut usize) -> El {
    *runs += 1;
    canvas(shape)
        .key(format!("run-{runs}"))
        .pin(Some(0.0), Some(0.0), Some(0.0), Some(0.0))
}

/// The box's rectangle at `place` in its parent element, with a size that is a length: not below 0 and not a NaN.
fn placed(b: &PaintedBox, (x, y): (f64, f64)) -> Rect {
    let length = |v: f64| if v.is_finite() { v.max(0.0) } else { 0.0 };
    Rect {
        x,
        y,
        w: length(b.w),
        h: length(b.h),
    }
}

/// Whether anything drawn inside box `i` (the boxes up to `end`) reaches outside the box's rounded rectangle, border and shadows
/// of those boxes counted (`PaintBounds`): when nothing does, a clip cuts nothing. The rounded rectangle holds the box's
/// rectangle less `radius * (1 - 1/sqrt 2)` on each side, which is what is tested for a box with rounded corners.
fn sticks_out(boxes: &[PaintedBox], rects: &[Option<Rect>], i: usize, end: usize) -> bool {
    let Some(frame) = rects[i] else { return false };
    let r = boxes[i]
        .radius
        .clamp(0.0, (frame.w.min(frame.h) / 2.0).max(0.0));
    let inset = r * (1.0 - std::f64::consts::FRAC_1_SQRT_2);
    let (x0, y0) = (frame.x + inset, frame.y + inset);
    let (x1, y1) = (frame.x + frame.w - inset, frame.y + frame.h - inset);
    (i + 1..end).any(|j| {
        let (Some(w), b) = (rects[j], &boxes[j]) else {
            return false;
        };
        let reach = b.paint_bounds;
        // A comparison with a NaN is false, so a box that is not a number counts as sticking out.
        !(w.x - reach.left >= x0
            && w.y - reach.top >= y0
            && w.x + w.w + reach.right <= x1
            && w.y + w.h + reach.bottom <= y1)
    })
}

/// For each box, the index after the last box inside it: the boxes after it whose chain of parents leads to it. A box that is
/// not drawn (a repeated id) is inside whatever it follows and holds nothing.
fn ends(boxes: &[PaintedBox], rects: &[Option<Rect>]) -> Vec<usize> {
    let mut depth: Vec<usize> = Vec::with_capacity(boxes.len());
    let mut at_id: HashMap<&str, usize> = HashMap::with_capacity(boxes.len());
    let mut end = vec![boxes.len(); boxes.len()];
    // The boxes whose contents are still going on, the deepest last.
    let mut open: Vec<usize> = Vec::new();
    for (i, b) in boxes.iter().enumerate() {
        let d = b
            .parent
            .as_deref()
            .and_then(|p| at_id.get(p))
            .map_or(0, |&p| depth[p] + 1);
        depth.push(d);
        if rects[i].is_none() {
            continue;
        }
        at_id.entry(b.id.as_str()).or_insert(i);
        while let Some(&top) = open.last() {
            if depth[top] < d {
                break;
            }
            end[top] = i;
            open.pop();
        }
        open.push(i);
    }
    end
}
