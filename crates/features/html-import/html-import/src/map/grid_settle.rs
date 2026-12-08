//! A fill item never reaches a track that hugs (`docs/grid-layout.md` section 5.1 rules G6 a and G6 b): the layout core
//! keeps the stored size of a fill child whose span holds a hug track, and the importer stores none, so such an item
//! hugs. Which track an item lands in is the layout core's own placement (`meldframe_layout::grid_spots`, the rule the
//! export reads too), asked once for each grid frame after the tree is made; the frame's own size is known by then,
//! and so is that of its parent, which may itself have turned an axis to hug. A frame that turns hug takes its
//! non-grid children that fill with it (rule G1: no fill under a parent that hugs), and a grid child decides its items
//! again when its own turn comes.

use super::node::{Spec, blank};
use meldframe_layout::grid_spots;
use meldframe_protocol::{LayoutMode, NodeKind, SizeMode, Track, TrackKind};

/// Settle `spec` and everything under it.
pub(super) fn settle(spec: &mut Spec) {
    if spec.node.kind == NodeKind::Frame && spec.node.layout == LayoutMode::Grid {
        items(spec);
    }
    for kid in &mut spec.kids {
        settle(kid);
    }
}

/// Does any track of `list` from `from` (counted from 0) for `count` hug? A track past the list is `implicit`, and a
/// fill track of a frame that hugs the axis hugs (G6 a).
fn hugs(list: &[Track], from: usize, count: usize, hug_axis: bool, implicit: bool) -> bool {
    (from..from + count).any(|i| {
        list.get(i).map_or(implicit, |t| {
            t.kind == TrackKind::Hug || (t.kind == TrackKind::Fill && hug_axis)
        })
    })
}

/// The cell of each flow item of grid frame `spec`: `(index of the kid, column, row, columns, rows)`.
fn spots(spec: &Spec) -> Vec<(usize, usize, usize, usize, usize)> {
    let mut list = Vec::with_capacity(spec.kids.len() + 1);
    let mut frame = blank(NodeKind::Frame);
    frame.id = "g".into();
    frame.layout = LayoutMode::Grid;
    frame.columns.clone_from(&spec.node.columns);
    frame.rows.clone_from(&spec.node.rows);
    list.push(frame);
    for (i, kid) in spec.kids.iter().enumerate() {
        // Only what the placement reads: the cell, whether it is in the flow, and the order.
        let mut stub = blank(NodeKind::Rect);
        stub.id = format!("k{i:05}");
        stub.pos = format!("a{i:05}");
        stub.parent_id = Some("g".into());
        stub.cell = kid.node.cell;
        stub.absolute = kid.node.absolute;
        list.push(stub);
    }
    grid_spots(&list, "g")
        .into_iter()
        .filter_map(|(id, col, row, cols, rows)| {
            let i: usize = id.strip_prefix('k')?.parse().ok()?;
            Some((i, col - 1, row - 1, cols, rows))
        })
        .collect()
}

/// Turn the fill items of a grid frame whose span holds a hug track into hug.
fn items(spec: &mut Spec) {
    let (hug_w, hug_h) = (spec.node.sw == SizeMode::Hug, spec.node.sh == SizeMode::Hug);
    // A cell that reaches past the last column is a column a browser adds (an implicit track); the model has none, so
    // the layout places the item by its cursor with the span cut, and the cell is listed.
    let columns = spec.node.columns.len().max(1) as u64;
    for kid in &mut spec.kids {
        if let Some(c) = kid.node.cell {
            let end = c.col.map_or(0, |l| u64::from(l) - 1) + u64::from(c.col_span);
            if end > columns {
                let at = c.col.map_or(String::new(), |l| format!("line {l}, "));
                let said = format!("{at}span {}", c.col_span);
                kid.notes
                    .lose("grid-column", &said, "refused_implicit_track");
            }
        }
    }
    for (i, col, row, cols, rows) in spots(spec) {
        let wide = hugs(&spec.node.columns, col, cols, hug_w, false);
        // A frame with no columns has one fill column, and rows past the list are hug rows.
        let wide = wide || (spec.node.columns.is_empty() && hug_w);
        let tall = hugs(&spec.node.rows, row, rows, hug_h, true);
        let kid = &mut spec.kids[i];
        if wide {
            hug_axis(kid, true, "its track hugs");
        }
        if tall {
            hug_axis(kid, false, "its track hugs");
        }
    }
}

/// A fill that cannot be one is hug, and says so: a browser stretches the item to its track, which is as large as the
/// largest item in it, so the item is as large as the track only when it is that one. What fills under it hugs too (rule
/// G1), except under a grid, which says it by its own tracks when it is settled.
fn hug_axis(spec: &mut Spec, horizontal: bool, why: &str) {
    let (mode, prop) = if horizontal {
        (&mut spec.node.sw, "width")
    } else {
        (&mut spec.node.sh, "height")
    };
    if *mode != SizeMode::Fill {
        return;
    }
    *mode = SizeMode::Hug;
    let to = format!("hug: {why}");
    if !spec.notes.retarget(prop, &to) {
        spec.notes.change(prop, "stretched", &to);
    }
    if spec.node.layout == LayoutMode::Grid {
        return;
    }
    for kid in &mut spec.kids {
        hug_axis(kid, horizontal, "its parent hugs");
    }
}
