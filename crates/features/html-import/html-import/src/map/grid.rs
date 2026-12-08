//! The frame of a grid and how its items sit in it (`docs/import-html.md` section 13, `docs/grid-layout.md` section 7):
//! the tracks, the one gap, `justify-items` and `align-items`, and for an item `justify-self` and `align-self`.
//!
//! The model keeps one gap and one alignment for the whole frame, so what a browser can say and the model cannot is
//! listed on the node, never guessed: the other gap, an item that places itself away from its frame, free space
//! between tracks. A grid item with an auto size stretches into its cell, which the model says as fill; a frame that
//! aligns its items (`start`, `center`, `end`) makes them hug, and a `justify-self: stretch` on one item is its fill.

use super::grid_tracks;
use super::node::after_safe;
use super::notes::Notes;
use super::size::converted;
use crate::css::Style;
use meldframe_protocol::{Align, Justify, SizeMode, Track};

/// How an item sits in its cell on one axis, as CSS says it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Fit {
    /// `normal` and `stretch`: the item fills the cell.
    Stretch,
    Start,
    Center,
    End,
    /// `baseline` and the rest: the model has no place for it.
    Other,
}

impl Fit {
    pub fn read(v: &str) -> Fit {
        let v = v.trim().to_ascii_lowercase();
        match after_safe(&v) {
            "normal" | "stretch" => Fit::Stretch,
            "start" | "flex-start" | "self-start" | "left" => Fit::Start,
            "center" => Fit::Center,
            "end" | "flex-end" | "self-end" | "right" => Fit::End,
            _ => Fit::Other,
        }
    }

    /// What the model keeps for it: it has no stretch (the sizes of the items say it), so that is `start`.
    fn kept(self) -> Fit {
        match self {
            Fit::Stretch | Fit::Other => Fit::Start,
            f => f,
        }
    }
}

/// How the frame places its items: `justify-items` across, `align-items` down.
#[derive(Debug, Clone, Copy)]
pub(super) struct Items {
    pub x: Fit,
    pub y: Fit,
}

/// A grid frame as the mapping needs it.
pub(super) struct Frame {
    pub items: Items,
    pub align: Align,
    pub justify: Justify,
    pub gap: f64,
    pub columns: Vec<Track>,
    pub rows: Vec<Track>,
}

/// `justify-items` or `align-items` of the frame. A value the model has no place for is listed and is `start`.
fn items_of(s: &Style, n: &mut Notes, prop: &str) -> Fit {
    let Some(raw) = s.get(prop).map(str::trim) else {
        return Fit::Stretch;
    };
    let fit = Fit::read(raw);
    if fit == Fit::Other {
        n.lose(prop, raw, "refused_not_modelled");
    }
    fit
}

/// A gap in pixels: `None` when it is not declared; one that is not a length is listed and is 0.
fn gap_len(s: &Style, n: &mut Notes, prop: &str) -> Option<f64> {
    let raw = s.get(prop).map(str::trim)?;
    match s.len(prop) {
        Some(l) if l.px >= 0.0 => {
            converted(s, n, prop, raw, l);
            Some(l.px)
        }
        Some(_) => {
            n.lose(prop, raw, "refused_negative");
            Some(0.0)
        }
        None => {
            n.lose(prop, raw, "refused_unreadable");
            Some(0.0)
        }
    }
}

/// The one gap of the model. The columns come first: the gap between columns is the one that shows when there are
/// two, and with one column (or none) the row gap is. The other is listed when it differs, since the model cannot
/// hold two. A template that was refused has an unknown number of columns, and counts as several.
fn gap(s: &Style, n: &mut Notes, columns: usize, refused: bool) -> f64 {
    let (col, row) = (gap_len(s, n, "column-gap"), gap_len(s, n, "row-gap"));
    if columns >= 2 || refused {
        let g = col.unwrap_or(0.0);
        if (row.unwrap_or(0.0) - g).abs() > f64::EPSILON {
            n.lose(
                "row-gap",
                s.get("row-gap").unwrap_or_default(),
                "refused_two_gaps",
            );
        }
        g
    } else {
        row.unwrap_or(0.0)
    }
}

/// The properties of a grid container that the model has no field for, or holds only in its initial value.
fn leftovers(s: &Style, n: &mut Notes) {
    if let Some(raw) = s.get("justify-content").map(str::trim) {
        let v = raw.to_ascii_lowercase();
        if !matches!(after_safe(&v), "normal" | "start" | "flex-start" | "left") {
            n.lose("justify-content", raw, "refused_not_modelled");
        }
    }
    // Rows past the template are hug rows (`max-content`), as the export writes them, and columns past it are the
    // browser's `auto`; anything else of the implicit grid is refused.
    for (prop, ok) in [
        ("grid-auto-rows", ["auto", "max-content"]),
        ("grid-auto-columns", ["auto", "auto"]),
        ("grid-auto-flow", ["row", "row"]),
    ] {
        if let Some(raw) = s.get(prop).map(str::trim)
            && !ok.contains(&raw.to_ascii_lowercase().as_str())
        {
            n.lose(prop, raw, "refused_grid");
        }
    }
}

/// Read a grid container: the tracks, the gap, the alignment of the items.
pub(super) fn frame(s: &Style, n: &mut Notes) -> Frame {
    let columns = grid_tracks::read(s, n, "grid-template-columns");
    let rows = grid_tracks::read(s, n, "grid-template-rows");
    let items = Items {
        x: items_of(s, n, "justify-items"),
        y: items_of(s, n, "align-items"),
    };
    leftovers(s, n);
    let gap = gap(s, n, columns.list.len().max(1), columns.refused);
    Frame {
        items,
        align: match items.y.kept() {
            Fit::Center => Align::Center,
            Fit::End => Align::End,
            _ => Align::Start,
        },
        justify: match items.x.kept() {
            Fit::Center => Justify::Center,
            Fit::End => Justify::End,
            _ => Justify::Start,
        },
        gap,
        columns: columns.list,
        rows: rows.list,
    }
}

/// The size an item takes on one axis when the CSS leaves it auto: the cell (fill) when it stretches, else its content.
/// The tracks decide the rest afterwards (`grid_settle`): a fill never reaches a track that hugs.
pub(super) fn item_mode(s: Option<&Style>, g: Items, horizontal: bool) -> SizeMode {
    let (prop, frame) = if horizontal {
        ("justify-self", g.x)
    } else {
        ("align-self", g.y)
    };
    let own = s
        .and_then(|s| s.get(prop))
        .map(str::trim)
        .filter(|v| !v.eq_ignore_ascii_case("auto"));
    if own.map_or(frame, Fit::read) == Fit::Stretch {
        SizeMode::Fill
    } else {
        SizeMode::Hug
    }
}

/// An item that places itself differently from its frame: the model has the alignment on the frame only, so it is
/// listed. `stretch` is the item's size, and an item that says what its frame says loses nothing.
pub(super) fn own_place(s: &Style, g: Items, n: &mut Notes) {
    for (prop, frame) in [("justify-self", g.x), ("align-self", g.y)] {
        let Some(raw) = s.get(prop).map(str::trim) else {
            continue;
        };
        let own = Fit::read(raw);
        if raw.eq_ignore_ascii_case("auto") || own == Fit::Stretch {
            continue;
        }
        if own == Fit::Other || own != frame.kept() {
            n.lose(prop, raw, "refused_not_modelled");
        }
    }
}
