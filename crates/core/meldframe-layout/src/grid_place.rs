//! Grid boxes: the box of each child of a grid frame, from its cell, its size and the `justify` and `align` of the frame
//! (`docs/grid-layout.md` section 5.1, step 6).

use super::grid_tracks::span;
use super::{Layout, Rect};
use meldframe_protocol::{Align, Justify};

/// How much of the free room of a cell goes before the child: none, half or all of it.
fn share_of_justify(j: Justify) -> f64 {
    match j {
        Justify::Center => 0.5,
        Justify::End => 1.0,
        // `between` has no meaning in a grid and counts as start.
        Justify::Start | Justify::Between => 0.0,
    }
}

fn share_of_align(a: Align) -> f64 {
    match a {
        Align::Center => 0.5,
        Align::End => 1.0,
        Align::Start => 0.0,
    }
}

/// The offset of a child of `size` from the start of a cell of `cell`: its start margin, plus its `share` of the room the
/// cell has left once the margins are taken, never negative, so a child larger than its cell starts at the cell's edge
/// (CSS `safe`).
fn offset(cell: f64, size: f64, start: f64, end: f64, share: f64) -> f64 {
    start + (cell - size - start - end).max(0.0) * share
}

/// The start of each track along an axis that begins at `origin`, with `gap` between tracks.
fn starts(origin: f64, sizes: &[f64], gap: f64) -> Vec<f64> {
    let mut at = origin;
    sizes
        .iter()
        .map(|s| {
            let start = at;
            at += s + gap;
            start
        })
        .collect()
}

impl Layout<'_> {
    /// The boxes of the flow children of grid frame `i`, which sits at `r`, in sibling order.
    pub(super) fn grid_boxes(&mut self, i: usize, r: Rect) -> Vec<(usize, Rect)> {
        let nodes = self.nodes;
        let n = &nodes[i];
        let plan = self.grid_plan(i, r.w, r.h);
        let pad = n.pad();
        let col_at = starts(r.x + pad.left, &plan.cols, n.gap);
        let row_at = starts(r.y + pad.top, &plan.rows, n.gap);
        let justify = share_of_justify(n.justify);
        let align = share_of_align(n.align);
        let mut boxes = Vec::with_capacity(plan.kids.len());
        for (k, &c) in plan.kids.iter().enumerate() {
            let (spot, (w, h), (fill_w, fill_h)) =
                (plan.spots[k], plan.sizes[k], plan.stretched[k]);
            let m = nodes[c].margin();
            let cell_w = span(&plan.cols, spot.col, spot.cols, n.gap);
            let cell_h = span(&plan.rows, spot.row, spot.rows, n.gap);
            // A child the cell stretched fills it inside its margins; any other sits where justify and align say.
            let dx = if fill_w {
                m.left
            } else {
                offset(cell_w, w, m.left, m.right, justify)
            };
            let dy = if fill_h {
                m.top
            } else {
                offset(cell_h, h, m.top, m.bottom, align)
            };
            boxes.push((
                c,
                Rect {
                    x: col_at[spot.col] + dx,
                    y: row_at[spot.row] + dy,
                    w,
                    h,
                },
            ));
        }
        boxes
    }
}
