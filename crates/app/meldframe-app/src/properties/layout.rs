//! What the layout fields of the properties panel say about the node: the sides it has, whether its parent lays out, and
//! the settings that have no effect where it is (the rules of `docs/fidelity-contract.md`, G1 and the sizing table).

use meldframe_app_model::{Axis, LayoutNote, Sides};
use meldframe_layout::is_layout_frame;
use meldframe_protocol::{LayoutMode, Node, NodeKind, Pad, SizeMode, Track, TrackKind};

/// The implicit track a span meets when it runs past the written rows (an auto row hugs).
const HUG_TRACK: Track = Track {
    kind: TrackKind::Hug,
    size: None,
};

pub fn sides(p: Pad) -> Sides {
    Sides {
        top: p.top,
        right: p.right,
        bottom: p.bottom,
        left: p.left,
    }
}

/// The one value all four sides share, `None` when they differ.
pub fn uniform(p: Pad) -> Option<f64> {
    (p.top == p.right && p.right == p.bottom && p.bottom == p.left).then_some(p.top)
}

/// The settings of `n` that have no effect under `parent` (`None` for a node at the top of the file), in a fixed order:
/// width, then height, then margin, then absolute. The rules are those of the layout core: a node with a parent frame
/// is judged as `layout_findings` judges it (an absolute node is never a `fill_under_hug`), and an absolute node is
/// placed at its own `w` and `h` whatever its parent (`place.rs`), so a `fill` on it has no effect.
pub fn layout_notes(n: &Node, parent: Option<&Node>) -> Vec<LayoutNote> {
    let flows = parent.is_some_and(is_layout_frame);
    let mut out = Vec::new();
    for (axis, mode, parent_mode) in [
        (Axis::Width, n.sw, parent.map(|p| p.sw)),
        (Axis::Height, n.sh, parent.map(|p| p.sh)),
    ] {
        if mode == SizeMode::Fill && parent.is_some() {
            if n.absolute {
                out.push(LayoutNote::AbsoluteFillIgnored { axis });
            } else if !flows || parent_mode == Some(SizeMode::Hug) {
                // `fill` needs a parent that lays out and does not hug on that axis; the node keeps its own size otherwise.
                out.push(LayoutNote::FillUnderHug { axis });
            }
        }
        // `hug` means something for text and for a frame with auto layout; the rest is laid out as `fixed`.
        let hugs = n.kind == NodeKind::Text || is_layout_frame(n);
        if mode == SizeMode::Hug && !hugs {
            out.push(LayoutNote::HugIgnored { axis });
        }
    }
    // Margin and absolute mean something only in the flow of an auto layout frame: a node at the top of the file has
    // none, and an absolute node is out of the flow (`place.rs` puts it at its own offset, without the margin).
    let m = n.margin();
    if (!flows || n.absolute) && m.horizontal() + m.vertical() > 0.0 {
        out.push(LayoutNote::MarginIgnored {});
    }
    if n.absolute && !flows {
        out.push(LayoutNote::AbsoluteIgnored {});
    }
    if n.absolute {
        return out;
    }
    // The grid notes: a cell names a place only in a grid frame; `between` counts as `start` there; and a fill child
    // whose span holds a hug track (an auto row hugs too) keeps its own size (rule G6 b of `docs/grid-layout.md`).
    if n.cell.is_some() && !parent.is_some_and(|p| p.layout == LayoutMode::Grid) {
        out.push(LayoutNote::CellOnFlowParent {});
    }
    // `between` spreads children along the main axis; a grid places every child in its cell, so it counts as `start`.
    if n.layout == LayoutMode::Grid && n.justify == meldframe_protocol::Justify::Between {
        out.push(LayoutNote::BetweenIgnoredInGrid {});
    }
    let p = match parent {
        Some(p) if p.layout == LayoutMode::Grid => p,
        _ => return out,
    };
    if p.justify == meldframe_protocol::Justify::Between {
        out.push(LayoutNote::BetweenIgnoredInGrid {});
    }
    let written: &[meldframe_protocol::Track] = if n.sw == SizeMode::Fill || n.sh == SizeMode::Fill
    {
        &p.rows
    } else {
        &[]
    };
    let _ = written;
    for (axis, mode, tracks) in [
        (Axis::Width, n.sw, &p.columns),
        (Axis::Height, n.sh, &p.rows),
    ] {
        if mode != SizeMode::Fill {
            continue;
        }
        let hug_axis = (if axis == Axis::Width { p.sw } else { p.sh }) == SizeMode::Hug;
        let cell = n.cell;
        let (line, count) = match (axis, cell.as_ref()) {
            (Axis::Width, Some(c)) => (c.col, c.col_span.max(1)),
            (Axis::Height, Some(c)) => (c.row, c.row_span.max(1)),
            _ => (None, 1),
        };
        let mut span: Vec<&meldframe_protocol::Track> = Vec::new();
        if let Some(line) = line {
            let start = (line as usize).saturating_sub(1);
            span.extend(tracks.iter().skip(start).take(count as usize));
            if axis == Axis::Height {
                // Rows past the explicit list are auto rows, and an auto row hugs (`grid-auto-rows:max-content`).
                let end = start + count as usize;
                let implicit = end.saturating_sub(tracks.len());
                for _ in 0..implicit {
                    span.push(&HUG_TRACK);
                }
            }
        } else {
            // An auto-placed child: the spot comes from the cursor; be conservative and note only when every
            // track of the axis hugs or is a fill of a hugging frame.
            span.extend(tracks.iter());
            if axis == Axis::Height {
                span.push(&HUG_TRACK);
            }
        }
        let holds = span
            .iter()
            .any(|t| t.kind == TrackKind::Hug || (t.kind == TrackKind::Fill && hug_axis));
        if holds {
            out.push(LayoutNote::FillChildFixedInHugTrack { axis });
        }
    }
    out
}
