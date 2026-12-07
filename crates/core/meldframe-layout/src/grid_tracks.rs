//! Grid tracks: the size of every column and row of a grid frame, and of each child in its cell (`docs/grid-layout.md`
//! section 5.1, steps 2 to 5, and rule G6).
//!
//! A frame that hugs an axis sizes its fill tracks there as hug (G6 a), so on that axis no track shares a free space, and
//! its own size there is the tracks, the gaps and the padding. A fill child whose span holds a hug track keeps its stored
//! size (G6 b). The size of a hug track is `grid_hug.rs`'s.

use super::Layout;
use super::grid::{self, Spot};
use super::grid_hug::{Ask, Spec, asks_hug, hug_sizes};
use meldframe_protocol::{Cell, Node, SizeMode, Track, TrackKind};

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

/// The tracks of one axis as the lists give them (`default` when a list is empty, the one fill column of a grid with no
/// `columns`) and, past the list, as many `implicit` tracks as the children reach.
fn specs(list: &[Track], default: Option<Spec>, reached: usize, implicit: Spec) -> Vec<Spec> {
    let mut out: Vec<Spec> = list.iter().map(spec).collect();
    if out.is_empty() {
        out.extend(default);
    }
    out.resize(out.len().max(reached), implicit);
    out
}

/// A fill track of a frame that hugs the axis is a hug track (rule G6 a).
fn under(hugs: bool, s: Spec) -> Spec {
    match s.kind {
        TrackKind::Fill if hugs => Spec {
            kind: TrackKind::Hug,
            size: 0.0,
        },
        _ => s,
    }
}

/// What a grid frame is made of, with no size read: its children, where each sits, and its tracks as sizing reads them
/// (`columns` and `rows`, with a fill track of a hugging axis already hug) and as the file wrote them (`raw_columns` and
/// `raw_rows`: the default column is fill, the rows past the list are hug).
#[derive(Debug, Clone)]
pub(super) struct Shape {
    /// The flow children, in sibling order (the absolute ones take no cell).
    pub kids: Vec<usize>,
    pub spots: Vec<Spot>,
    pub columns: Vec<Spec>,
    pub rows: Vec<Spec>,
    pub raw_columns: Vec<TrackKind>,
    pub raw_rows: Vec<TrackKind>,
}

/// What a grid frame resolved to: its shape, the size of every track and the size of each child.
#[derive(Debug, Clone)]
pub(super) struct Plan {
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
    /// The size the frame has when it hugs: the tracks, the gaps and the padding, for each axis.
    pub total: (f64, f64),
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
pub(super) fn holds_hug(kinds: &[TrackKind], start: usize, count: usize) -> bool {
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

/// The length of all of `sizes` with `gap` between them, and `pad` around.
fn total(sizes: &[f64], gap: f64, pad: f64) -> f64 {
    sizes.iter().sum::<f64>() + gap * sizes.len().saturating_sub(1) as f64 + pad
}

fn kinds(specs: &[Spec]) -> Vec<TrackKind> {
    specs.iter().map(|s| s.kind).collect()
}

/// Whether the child at `s` has anything to say about the hug tracks of an axis (`grid_hug::asks_hug`).
fn needs(kinds: &[TrackKind], s: Spot, horizontal: bool) -> bool {
    let (start, count) = if horizontal {
        (s.col, s.cols)
    } else {
        (s.row, s.rows)
    };
    asks_hug(kinds, start, count)
}

impl Layout<'_> {
    /// The shape of grid frame `i`: pure, from the node list alone.
    pub(super) fn grid_shape(&self, i: usize) -> Shape {
        let n: &Node = &self.nodes[i];
        let kids = self.flow_children(&n.id);
        let cells: Vec<Option<Cell>> = kids.iter().map(|&c| self.nodes[c].cell).collect();
        let fill = Spec {
            kind: TrackKind::Fill,
            size: 1.0,
        };
        let hug = Spec {
            kind: TrackKind::Hug,
            size: 0.0,
        };
        let columns = specs(&n.columns, Some(fill), 0, fill);
        let placed = grid::assign(&cells, columns.len());
        let rows = specs(&n.rows, None, placed.rows, hug);
        let (hug_w, hug_h) = (n.sw == SizeMode::Hug, n.sh == SizeMode::Hug);
        Shape {
            kids,
            spots: placed.spots,
            raw_columns: kinds(&columns),
            raw_rows: kinds(&rows),
            columns: columns.into_iter().map(|s| under(hug_w, s)).collect(),
            rows: rows.into_iter().map(|s| under(hug_h, s)).collect(),
        }
    }

    /// Size the tracks of grid frame `i`, whose own box is `w` by `h` (on an axis where the frame hugs, the number is not
    /// read: the tracks make the size), and the children in them: columns first, then the children's widths (a text that
    /// wraps at its column's width decides its height), then rows, then heights.
    pub(super) fn grid_plan(&mut self, i: usize, w: f64, h: f64) -> Plan {
        let nodes = self.nodes;
        let n = &nodes[i];
        let Shape {
            kids,
            spots,
            columns,
            rows,
            ..
        } = self.grid_shape(i);
        let col_kinds = kinds(&columns);
        let row_kinds = kinds(&rows);
        let pad = n.pad();

        let mut asks = Vec::new();
        for (k, &c) in kids.iter().enumerate() {
            let s = spots[k];
            if needs(&col_kinds, s, true) {
                let outer = self.size_of(c, None, None).0 + nodes[c].margin().horizontal();
                asks.push(Ask {
                    start: s.col,
                    count: s.cols,
                    outer,
                });
            }
        }
        let col_hug = hug_sizes(&columns, n.gap, &asks);
        let cols = axis(&columns, &col_hug, n.gap, w - pad.horizontal());

        // A fill child takes its columns minus its margins, unless they hold a hug track: then it keeps its own width.
        let widths: Vec<Option<f64>> = kids
            .iter()
            .zip(&spots)
            .map(|(&c, s)| {
                let fill = nodes[c].sw == SizeMode::Fill && !holds_hug(&col_kinds, s.col, s.cols);
                fill.then(|| {
                    (span(&cols, s.col, s.cols, n.gap) - nodes[c].margin().horizontal()).max(0.0)
                })
            })
            .collect();

        let mut asks = Vec::new();
        for (k, &c) in kids.iter().enumerate() {
            let s = spots[k];
            if needs(&row_kinds, s, false) {
                let outer = self.size_of(c, widths[k], None).1 + nodes[c].margin().vertical();
                asks.push(Ask {
                    start: s.row,
                    count: s.rows,
                    outer,
                });
            }
        }
        let row_hug = hug_sizes(&rows, n.gap, &asks);
        let rows_px = axis(&rows, &row_hug, n.gap, h - pad.vertical());

        let mut sizes = Vec::with_capacity(kids.len());
        let mut stretched = Vec::with_capacity(kids.len());
        for (k, &c) in kids.iter().enumerate() {
            let s = spots[k];
            let fill = nodes[c].sh == SizeMode::Fill && !holds_hug(&row_kinds, s.row, s.rows);
            let height = fill.then(|| {
                (span(&rows_px, s.row, s.rows, n.gap) - nodes[c].margin().vertical()).max(0.0)
            });
            sizes.push(self.size_of(c, widths[k], height));
            stretched.push((widths[k].is_some(), height.is_some()));
        }
        let size = (
            total(&cols, n.gap, pad.horizontal()),
            total(&rows_px, n.gap, pad.vertical()),
        );
        Plan {
            kids,
            spots,
            col_kinds,
            row_kinds,
            cols,
            rows: rows_px,
            sizes,
            stretched,
            total: size,
        }
    }
}
