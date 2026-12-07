//! Findings of grid frames: a cell past the last column, tracks wider than a fixed frame, a fill that resolves to nothing.
//!
//! They are the rows of `docs/grid-layout.md` section 5.6 and, as every finding, report and never change the layout.

use super::findings::{LayoutFinding, finding};
use super::grid::is_outside;
use super::{Layout, Rect};
use meldframe_protocol::{Node, SizeMode, TrackKind};

/// `grid_cell_outside` for each flow child of grid frame `n` whose cell reaches past the last column. Pure: it reads the
/// cells and the number of columns only.
pub(super) fn cell_findings(layout: &Layout, n: &Node, out: &mut Vec<LayoutFinding>) {
    let columns = n.columns.len().max(1);
    for c in layout.flow_children(&n.id) {
        let k = &layout.nodes[c];
        if is_outside(k.cell.as_ref(), columns) {
            out.push(finding(k, "grid_cell_outside", format!(
                "{} has a cell that reaches past the last of the {columns} column(s) of {}: it is placed in the next free cell and its column span is cut to fit",
                k.name, n.name
            )));
        }
    }
}

/// `overflow` and `zero_fill` for grid frame `i`, whose box is `r`: what the tracks and the children's sizes come to.
pub(super) fn size_findings(layout: &mut Layout, i: usize, r: Rect, out: &mut Vec<LayoutFinding>) {
    let nodes = layout.nodes;
    let n = &nodes[i];
    let plan = layout.grid_plan(i, r.w, r.h);
    let pad = n.pad();
    let axes = [
        (
            "horizontal",
            "column",
            &plan.cols,
            &plan.col_kinds,
            r.w - pad.horizontal(),
            n.sw,
        ),
        (
            "vertical",
            "row",
            &plan.rows,
            &plan.row_kinds,
            r.h - pad.vertical(),
            n.sh,
        ),
    ];
    for (axis, track, sizes, kinds, inner, mode) in axes {
        // A frame that hugs an axis is as large as its tracks there; it cannot overflow it.
        if mode == SizeMode::Hug {
            continue;
        }
        let used = sizes.iter().sum::<f64>() + n.gap * sizes.len().saturating_sub(1) as f64;
        if used > inner + 1e-6 {
            out.push(finding(n, "overflow", format!("The tracks and gaps of {} need {used} but its content box is {inner} along the {axis} axis", n.name)));
        }
        let narrow = sizes
            .iter()
            .zip(kinds)
            .position(|(s, k)| *k == TrackKind::Fill && *s < 1.0);
        if let Some(at) = narrow {
            out.push(finding(
                n,
                "zero_fill",
                format!(
                    "Fill {track} {} of {} resolves to less than 1 px",
                    at + 1,
                    n.name
                ),
            ));
        }
    }
    for (k, &c) in plan.kids.iter().enumerate() {
        let (stretched, (w, h)) = (plan.stretched[k], plan.sizes[k]);
        if (stretched.0 && w < 1.0) || (stretched.1 && h < 1.0) {
            out.push(finding(
                &nodes[c],
                "zero_fill",
                format!("{} is fill but resolves to less than 1 px", nodes[c].name),
            ));
        }
    }
}
