//! Findings of grid frames: a cell past the last column, tracks wider than a fixed frame, a fill that resolves to nothing,
//! and what hug turns into something else (a fill track of a hugging frame, a fill child in a hug track, a span over hug
//! tracks).
//!
//! They are the rows of `docs/grid-layout.md` section 5.6 and, as every finding, report and never change the layout. The
//! three of hug read the tracks and the modes and no size, so they are made for a frame whatever its children measure.

use super::findings::{LayoutFinding, finding};
use super::grid::is_outside;
use super::{Layout, Rect};
use meldframe_protocol::{Node, SizeMode, TrackKind};

/// The words of an axis: the findings say width and column, or height and row.
struct Words {
    length: &'static str,
    track: &'static str,
}

const HORIZONTAL: Words = Words {
    length: "width",
    track: "column",
};
const VERTICAL: Words = Words {
    length: "height",
    track: "row",
};

/// `fill_track_under_hug` (G6 a) for grid frame `i`: once for each axis it hugs, naming the fill tracks the file wrote
/// (the default column of a grid with no `columns` is not one the file holds), then, for each flow child, `fill_under_hug`
/// (G6 b) for each axis it fills where its span holds a hug track, and `span_over_hug` (section 5.5) for each axis where it
/// spans two or more hug tracks and no fill track. A hug track is one the file wrote or a fill track the frame turns into
/// one. Pure: it reads the tracks, the cells and the modes only.
pub(super) fn hug_findings(layout: &Layout, i: usize, out: &mut Vec<LayoutFinding>) {
    let n = &layout.nodes[i];
    let shape = layout.grid_shape(i);
    for (words, mode, written) in [(&HORIZONTAL, n.sw, &n.columns), (&VERTICAL, n.sh, &n.rows)] {
        let fills: Vec<String> = written
            .iter()
            .enumerate()
            .filter(|(_, t)| t.kind == TrackKind::Fill)
            .map(|(k, _)| (k + 1).to_string())
            .collect();
        if mode == SizeMode::Hug && !fills.is_empty() {
            let plural = if fills.len() > 1 { "s" } else { "" };
            out.push(finding(n, "fill_track_under_hug", format!(
                "Fill {}{plural} {} of {} {} sized as hug, because {} hugs its {}: the weights mean nothing there",
                words.track, fills.join(", "), n.name, if fills.len() > 1 { "are" } else { "is" }, n.name, words.length
            )));
        }
    }
    for (k, &c) in shape.kids.iter().enumerate() {
        let (child, spot) = (&layout.nodes[c], shape.spots[k]);
        let axes = [
            (
                &HORIZONTAL,
                child.sw,
                spot.col,
                spot.cols,
                &shape.columns,
                &shape.raw_columns,
            ),
            (
                &VERTICAL,
                child.sh,
                spot.row,
                spot.rows,
                &shape.rows,
                &shape.raw_rows,
            ),
        ];
        for (words, fill, start, count, tracks, raw) in axes {
            let covered = start..start + count;
            let hug = tracks[covered.clone()]
                .iter()
                .filter(|s| s.kind == TrackKind::Hug)
                .count();
            let has_fill = tracks[covered.clone()]
                .iter()
                .any(|s| s.kind == TrackKind::Fill);
            if fill == SizeMode::Fill && hug > 0 {
                let written = raw[covered.clone()].contains(&TrackKind::Hug);
                let why = if written {
                    "a hug track".to_string()
                } else {
                    format!(
                        "a fill track that {} turns into a hug track, because it hugs its {}",
                        n.name, words.length
                    )
                };
                out.push(finding(child, "fill_under_hug", format!(
                    "{} is fill on the {}, but its span holds {why}: it keeps its own {}, because a stretch in a hug track would take its own content (rule G6)",
                    child.name, words.length, words.length
                )));
            }
            if hug >= 2 && !has_fill {
                out.push(finding(child, "span_over_hug", format!(
                    "{} spans {hug} hug {}s of {} (the {}s {} to {}): how far each grows to hold it is outside the fidelity contract, so a browser may differ",
                    child.name, words.track, n.name, words.track, start + 1, start + count
                )));
            }
        }
    }
}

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
