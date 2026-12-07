//! One layout pass over a flat node list: the memoised sizes and the boxes, parents before children.

use super::{Rect, StubMeasurer, TextMeasurer, tree};
use meldframe_protocol::Node;
use std::collections::HashMap;

/// A node index with the fill sizes its parent gave it (as bit patterns).
pub(super) type MemoKey = (usize, Option<u64>, Option<u64>);

/// One layout pass over a flat node list.
pub(super) struct Layout<'a> {
    pub(super) nodes: &'a [Node],
    pub(super) measurer: &'a dyn TextMeasurer,
    kids: HashMap<Option<&'a str>, Vec<usize>>,
    pub(super) memo: HashMap<MemoKey, (f64, f64)>,
    pub(super) out: Vec<(usize, Rect)>,
}

impl<'a> Layout<'a> {
    pub(super) fn new(nodes: &'a [Node], measurer: &'a dyn TextMeasurer) -> Self {
        Layout {
            nodes,
            measurer,
            kids: tree::children_by_parent(nodes),
            memo: HashMap::new(),
            out: Vec::with_capacity(nodes.len()),
        }
    }

    pub(super) fn children(&self, id: &str) -> Vec<usize> {
        self.kids.get(&Some(id)).cloned().unwrap_or_default()
    }

    /// The children that take part in the flow of an auto layout frame: not the absolute ones.
    pub(super) fn flow_children(&self, id: &str) -> Vec<usize> {
        let mut kids = self.children(id);
        kids.retain(|&c| !self.nodes[c].absolute);
        kids
    }

    pub(super) fn roots(&self) -> Vec<usize> {
        self.kids.get(&None).cloned().unwrap_or_default()
    }
}

/// The box of every node reachable from a root, as indexes into `nodes`, in drawing order
/// (parent before children, siblings by position then id). Copies no strings, so it suits the hot
/// path in WASM.
pub fn compute_rects_indexed(nodes: &[Node], measurer: &dyn TextMeasurer) -> Vec<(usize, Rect)> {
    Layout::new(nodes, measurer).run()
}

/// Like [`compute_rects_indexed`], with node ids.
pub fn compute_rects(nodes: &[Node], measurer: &dyn TextMeasurer) -> Vec<(String, Rect)> {
    compute_rects_indexed(nodes, measurer)
        .into_iter()
        .map(|(i, r)| (nodes[i].id.clone(), r))
        .collect()
}

/// Where the flow children of grid frame `frame` sit: `(id, column, row, columns, rows)`, the lines from 1 and the
/// counts at least 1, in sibling order. Pure: the same placement rule the layout and the browser apply
/// (`docs/grid-layout.md` section 5.1, step 1), for the export, which writes a child's span from it and must agree
/// with the core (E3.6 slice 3). A node that is not a frame, or a frame that is not a grid, gives an empty list.
pub fn grid_spots(nodes: &[Node], frame: &str) -> Vec<(String, usize, usize, usize, usize)> {
    let Some(i) = nodes.iter().position(|n| n.id == frame) else {
        return Vec::new();
    };
    let layout = Layout::new(nodes, &StubMeasurer);
    let shape = layout.grid_shape(i);
    shape
        .kids
        .iter()
        .zip(shape.spots.iter())
        .map(|(&c, s)| (nodes[c].id.clone(), s.col + 1, s.row + 1, s.cols, s.rows))
        .collect()
}
