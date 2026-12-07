//! Grid tracks: the size of every column and row of a grid frame, and of each child in its cell (`docs/grid-layout.md`
//! section 5.1, steps 2 to 4).
//!
//! Slice 2a covers a frame whose own size is known. A hug track is as large as the largest outer size of the children that
//! start in it and cover that one track; a child that covers two or more tracks adds nothing to a hug track, and a frame
//! that hugs on an axis keeps its stored size there (`size.rs`): both belong to slice 2b.

use super::Layout;
use super::grid::{self, Spot};
use meldframe_protocol::{Cell, SizeMode, Track, TrackKind};

/// A track as sizing reads it: its kind and the fixed size or the fill weight.
#[derive(Debug, Clone, Copy)]
struct Spec {
    kind: TrackKind,
    size: f64,
}

fn spec(t: &Track) -> Spec {
    let size = t.size.filter(|s| s.is_finite());
    Spec {
        kind: t.kind,
        size: match t.kind {
            TrackKind::Fixed => size.unwrap_or(0.0).max(0.0),
            TrackKind::Fill => size.filter(|s| *s > 0.0).unwrap_or(1.0),
            TrackKind::Hug => 0.0,
        },
    }
}

/// What a grid frame resolved to: its children, where each sits, the size of every track and the size of each child.
#[derive(Debug, Clone)]
pub(super) struct Plan {
    /// The flow children, in sibling order (the absolute ones take no cell).
    pub kids: Vec<usize>,
    pub spots: Vec<Spot>,
    pub col_kinds: Vec<TrackKind>,
    pub row_kinds: Vec<TrackKind>,
    pub cols: Vec<f64>,
    pub rows: Vec<f64>,
    /// The size of each child.
    pub sizes: Vec<(f64, f64)>,
    /// Whether the cell gave the child its width and its height: a fill child whose span holds no hug track.
    pub stretched: Vec<(bool, bool)>,
}

/// The sizes of the tracks of one axis, in track order. A fixed track is its size, a hug track is the `hug` size the
/// children asked for, and the fill tracks share what is left of the content box by their weights (nothing when that is
/// negative, as `minmax(0, <w>fr)` does).
fn axis(specs: &[Spec], hug: &[f64], gap: f64, content: f64) -> Vec<f64> {
    let gaps = gap * specs.len().saturating_sub(1) as f64;
    let (mut used, mut weights) = (0.0, 0.0);
    for (s, &h) in specs.iter().zip(hug) {
        match s.kind {
            TrackKind::Fixed => used += s.size,
            TrackKind::Hug => used += h,
            TrackKind::Fill => weights += s.size,
        }
    }
    let per = if weights > 0.0 {
        (content - used - gaps).max(0.0) / weights
    } else {
        0.0
    };
    specs
        .iter()
        .zip(hug)
        .map(|(s, &h)| match s.kind {
            TrackKind::Fixed => s.size,
            TrackKind::Hug => h,
            TrackKind::Fill => s.size * per,
        })
        .collect()
}

/// Whether the `count` tracks from `start` include a hug track.
fn holds_hug(kinds: &[TrackKind], start: usize, count: usize) -> bool {
    kinds
        .iter()
        .skip(start)
        .take(count)
        .any(|k| *k == TrackKind::Hug)
}

/// The length of `count` tracks from `start` and the gaps between them.
pub(super) fn span(sizes: &[f64], start: usize, count: usize, gap: f64) -> f64 {
    let covered = sizes.iter().skip(start).take(count);
    covered.clone().sum::<f64>() + gap * covered.count().saturating_sub(1) as f64
}

impl Layout<'_> {
    /// Size the tracks of grid frame `i`, whose own box is `w` by `h`, and the children in them: columns first, then the
    /// children's widths (a text that wraps at its column's width decides its height), then rows, then heights.
    pub(super) fn grid_plan(&mut self, i: usize, w: f64, h: f64) -> Plan {
        let nodes = self.nodes;
        let n = &nodes[i];
        let kids = self.flow_children(&n.id);
        let cells: Vec<Option<Cell>> = kids.iter().map(|&c| nodes[c].cell).collect();
        let columns: Vec<Spec> = if n.columns.is_empty() {
            vec![Spec {
                kind: TrackKind::Fill,
                size: 1.0,
            }]
        } else {
            n.columns.iter().map(spec).collect()
        };
        let placed = grid::assign(&cells, columns.len());
        let mut rows: Vec<Spec> = n.rows.iter().map(spec).collect();
        let implicit = Spec {
            kind: TrackKind::Hug,
            size: 0.0,
        };
        rows.resize(rows.len().max(placed.rows), implicit);
        let col_kinds: Vec<TrackKind> = columns.iter().map(|s| s.kind).collect();
        let row_kinds: Vec<TrackKind> = rows.iter().map(|s| s.kind).collect();
        let pad = n.pad();

        let mut col_hug = vec![0.0_f64; columns.len()];
        for (k, &c) in kids.iter().enumerate() {
            let s = placed.spots[k];
            if s.cols == 1 && col_kinds[s.col] == TrackKind::Hug {
                let outer = self.size_of(c, None, None).0 + nodes[c].margin().horizontal();
                col_hug[s.col] = col_hug[s.col].max(outer);
            }
        }
        let cols = axis(&columns, &col_hug, n.gap, w - pad.horizontal());

        // A fill child takes its columns minus its margins, unless they hold a hug track: then it keeps its own width.
        let widths: Vec<Option<f64>> = kids
            .iter()
            .zip(&placed.spots)
            .map(|(&c, s)| {
                let fill = nodes[c].sw == SizeMode::Fill && !holds_hug(&col_kinds, s.col, s.cols);
                fill.then(|| {
                    (span(&cols, s.col, s.cols, n.gap) - nodes[c].margin().horizontal()).max(0.0)
                })
            })
            .collect();

        let mut row_hug = vec![0.0_f64; rows.len()];
        for (k, &c) in kids.iter().enumerate() {
            let s = placed.spots[k];
            if s.rows == 1 && row_kinds[s.row] == TrackKind::Hug {
                let outer = self.size_of(c, widths[k], None).1 + nodes[c].margin().vertical();
                row_hug[s.row] = row_hug[s.row].max(outer);
            }
        }
        let rows_px = axis(&rows, &row_hug, n.gap, h - pad.vertical());

        let mut sizes = Vec::with_capacity(kids.len());
        let mut stretched = Vec::with_capacity(kids.len());
        for (k, &c) in kids.iter().enumerate() {
            let s = placed.spots[k];
            let fill = nodes[c].sh == SizeMode::Fill && !holds_hug(&row_kinds, s.row, s.rows);
            let height = fill.then(|| {
                (span(&rows_px, s.row, s.rows, n.gap) - nodes[c].margin().vertical()).max(0.0)
            });
            sizes.push(self.size_of(c, widths[k], height));
            stretched.push((widths[k].is_some(), height.is_some()));
        }
        Plan {
            kids,
            spots: placed.spots,
            col_kinds,
            row_kinds,
            cols,
            rows: rows_px,
            sizes,
            stretched,
        }
    }
}
