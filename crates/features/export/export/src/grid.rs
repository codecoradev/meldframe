//! The declarations of a grid frame and of a child of one (`docs/grid-layout.md` section 7, rules G6 a and G6 b).
//! The track text and the frame rules are read from the node; the cell lines and the G6 b answer read the spot the
//! layout core placed the child at (`meldframe_layout::grid_spots`), so the HTML agrees with the canvas by asking
//! the one rule instead of computing it again.

use crate::decl::{Decl, d, px};
use meldframe_protocol::{Align, Justify, LayoutMode, Node, NodeKind, SizeMode, Track, TrackKind};

/// Where a child of a grid frame sits: the 1-based first column and row and the counts.
pub(crate) type Spot = (usize, usize, usize, usize);

/// Whether `n` is a grid frame.
pub(crate) fn is_grid(n: &Node) -> bool {
    n.kind == NodeKind::Frame && n.layout == LayoutMode::Grid
}

/// How many columns the frame lays its children into (the clamp of an auto-placed span).
pub(crate) fn column_count(n: &Node) -> usize {
    columns(n).len()
}

/// The columns of a grid frame as the browser sees them: an empty list is one fill column.
fn columns(n: &Node) -> Vec<Track> {
    if n.columns.is_empty() {
        vec![Track {
            kind: TrackKind::Fill,
            size: None,
        }]
    } else {
        n.columns.clone()
    }
}

/// A weight as the contract writes it: whole numbers without a fraction (`1`, `2`), else the value.
fn weight(w: f64) -> String {
    if w.fract() == 0.0 {
        format!("{}", w as u64)
    } else {
        format!("{w}")
    }
}

/// The text of one track: `120px`, `minmax(0,<w>fr)`, `max-content`; a fill track of a frame that hugs that axis is
/// `max-content` (rule G6 a).
fn track_text(t: &Track, hug_axis: bool) -> String {
    match t.kind {
        TrackKind::Fixed => px(t.size.unwrap_or(0.0)),
        TrackKind::Hug => "max-content".into(),
        TrackKind::Fill if hug_axis => "max-content".into(),
        TrackKind::Fill => format!("minmax(0,{}fr)", weight(t.size.unwrap_or(1.0))),
    }
}

/// The declarations of a grid frame, in the order of section 7.1, after the box and size declarations. `justify`
/// and `align` become the item rules of the frame, with `safe`; `between` has no meaning in a grid and counts as
/// `start`.
pub(crate) fn frame_decls(n: &Node) -> Vec<Decl> {
    let mut out = vec![d("display", "grid")];
    let cols = columns(n);
    let text: Vec<String> = cols
        .iter()
        .map(|t| track_text(t, n.sw == SizeMode::Hug))
        .collect();
    out.push(d("grid-template-columns", text.join(" ")));
    if !n.rows.is_empty() {
        let text: Vec<String> = n
            .rows
            .iter()
            .map(|t| track_text(t, n.sh == SizeMode::Hug))
            .collect();
        out.push(d("grid-template-rows", text.join(" ")));
    }
    out.push(d("grid-auto-rows", "max-content"));
    if n.gap > 0.0 {
        out.push(d("gap", px(n.gap)));
    }
    let p = n.pad();
    if let Some(v) = crate::decl::sides_pub(p.top, p.right, p.bottom, p.left) {
        out.push(d("padding", v));
    }
    let items = |a: Align| match a {
        Align::Start => "start",
        Align::Center => "safe center",
        Align::End => "safe end",
    };
    out.push(d("align-items", items(n.align)));
    let justify = match n.justify {
        Justify::Between => "start",
        Justify::Start => "start",
        Justify::Center => "safe center",
        Justify::End => "safe end",
    };
    out.push(d("justify-items", justify));
    out
}

/// Whether the span of the child at `spot` holds a track the frame sizes as hug on that axis (rule G6 b): a hug
/// track, or a fill track of a frame that hugs that axis (G6 a).
pub(crate) fn holds_hug(parent: &Node, spot: Spot, horizontal: bool) -> bool {
    let hug_axis = if horizontal {
        parent.sw == SizeMode::Hug
    } else {
        parent.sh == SizeMode::Hug
    };
    let written: &[Track] = if horizontal {
        &parent.columns
    } else {
        &parent.rows
    };
    let mut tracks: Vec<Track> = if horizontal && written.is_empty() {
        vec![Track {
            kind: TrackKind::Fill,
            size: None,
        }]
    } else {
        written.to_vec()
    };
    let (start, count) = if horizontal {
        (spot.0, spot.2)
    } else {
        (spot.1, spot.3)
    };
    if !horizontal {
        // Rows past the explicit list are auto rows, and `grid-auto-rows:max-content` makes each one hug
        // (section 7.1): a fill child in them keeps its stored size (G6 b), as in a hug track.
        let end = start - 1 + count.max(1);
        if end > tracks.len() {
            tracks.resize(
                end,
                Track {
                    kind: TrackKind::Hug,
                    size: None,
                },
            );
        }
    }
    tracks
        .iter()
        .skip(start - 1)
        .take(count.max(1))
        .any(|t| t.kind == TrackKind::Hug || (t.kind == TrackKind::Fill && hug_axis))
}

/// The cell lines of a child of a grid frame, from the spot the core placed it at: an explicit cell (col and row
/// named and the span inside the columns) is `grid-column:<col>` with the span above 1 as `/ span <n>` — span 1 is
/// the bare line number; an auto-placed child with a span above 1 is `grid-column:span <n>`, the count the spot
/// holds (the column span clamped at the columns, as the core clamps its cursor). Nothing is written for a child
/// without a span: the browser places it, as the core does (section 7.1).
pub(crate) fn child_decls(
    cell: Option<&meldframe_protocol::Cell>,
    spot: Spot,
    cols: usize,
) -> Vec<Decl> {
    let fits = cell.is_some_and(|c| {
        c.col.is_some_and(|col| {
            c.row.is_some()
                && (col as usize).saturating_sub(1) + (c.col_span as usize).max(1) <= cols
        })
    });
    let mut out = Vec::new();
    for (prop, line, count) in [
        ("grid-column", spot.0, spot.2),
        ("grid-row", spot.1, spot.3),
    ] {
        let value = if fits {
            if count > 1 {
                format!("{line} / span {count}")
            } else {
                format!("{line}")
            }
        } else if count > 1 {
            format!("span {count}")
        } else {
            continue;
        };
        out.push(d(prop, value));
    }
    out
}
