//! The order a drop reads the flow children in: a key for each sibling, and for a grid the reading order of its cells.
//!
//! A key is two numbers compared one after the other (`major`, then `minor`) with the total order of `f64::total_cmp`, so
//! no pair of finite numbers can mix the two (a single number such as `row * 1e6 + column` does, for a frame wider than
//! the factor) and a number that is not finite cannot make a comparison panic.
//!
//! In a grid the rows are bands: the boxes whose vertical extents overlap one another (one after the other, through a
//! chain of boxes) share a band, so the cells of one row read as one row whatever their heights are, and a pointer
//! beside a tall cell is in the row of its short neighbours. A cell reads as (the top of its band, the middle of its
//! box); the pointer as (the top of the band it is in, its x), and, in the gap between two bands, as the start of the
//! band under it, so a pointer in a gap between rows reads after the whole row above it and before the next one.

use meldframe_layout::Rect;
use meldframe_render::contains_point;
use std::cmp::Ordering;

/// The place of a sibling in the order a drop reads: `major` first, then `minor`.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) struct Key {
    pub(crate) major: f64,
    pub(crate) minor: f64,
}

impl Key {
    /// The key of a flow child: its middle on the main axis, with nothing to break a tie.
    pub(crate) fn mid(middle: f64) -> Self {
        Key {
            major: middle,
            minor: 0.0,
        }
    }

    /// The total order of the two numbers, the `major` one first.
    pub(crate) fn cmp(&self, other: &Key) -> Ordering {
        self.major
            .total_cmp(&other.major)
            .then(self.minor.total_cmp(&other.minor))
    }
}

/// The rows of a grid as seen from the boxes of its cells: (top, bottom) of each band, in order from the top.
pub(crate) struct Bands(Vec<(f64, f64)>);

impl Bands {
    pub(crate) fn of(boxes: impl Iterator<Item = Rect>) -> Self {
        let mut spans: Vec<(f64, f64)> = boxes.map(|r| (r.y, r.y + r.h)).collect();
        spans.sort_by(|a, b| a.0.total_cmp(&b.0));
        let mut bands: Vec<(f64, f64)> = Vec::new();
        for (top, bottom) in spans {
            match bands.last_mut() {
                Some(last) if top < last.1 => last.1 = last.1.max(bottom),
                _ => bands.push((top, bottom)),
            }
        }
        Bands(bands)
    }

    /// The reading key of a cell: the top of its band, then the middle of its box.
    pub(crate) fn cell(&self, r: Rect) -> Key {
        let after = self.0.partition_point(|b| b.0 <= r.y);
        Key {
            major: after.checked_sub(1).map_or(r.y, |i| self.0[i].0),
            minor: r.x + r.w / 2.0,
        }
    }

    /// The reading key of a pointer: in a band, the top of it and the pointer's x; in a gap above, between or below the
    /// bands, the start of the next band before every cell of it (or past every cell, under the last band).
    pub(crate) fn pointer(&self, at: (f64, f64)) -> Key {
        let after = self.0.partition_point(|b| b.0 <= at.1);
        if let Some(&(top, bottom)) = after.checked_sub(1).and_then(|i| self.0.get(i))
            && at.1 < bottom
        {
            return Key {
                major: top,
                minor: at.0,
            };
        }
        Key {
            major: self.0.get(after).map_or(f64::INFINITY, |b| b.0),
            minor: f64::NEG_INFINITY,
        }
    }
}

/// How many of the cells (in sibling order, each with the box the layout drew and its key) come before a drop at `at`:
/// the place it takes among them. Over a cell the drop goes before that cell (the first of them, when boxes overlap);
/// anywhere else it goes after every cell that reads before the pointer.
pub(crate) fn index_in_grid(cells: &[(Rect, Key)], at: (f64, f64)) -> usize {
    if let Some(over) = cells
        .iter()
        .position(|(r, _)| contains_point(*r, at.0, at.1))
    {
        return over;
    }
    let pointer = Bands::of(cells.iter().map(|(r, _)| *r)).pointer(at);
    cells
        .iter()
        .filter(|(_, k)| k.cmp(&pointer).is_lt())
        .count()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[cfg(target_arch = "wasm32")]
    use wasm_bindgen_test::wasm_bindgen_test as test;

    fn rect(x: f64, y: f64, w: f64, h: f64) -> Rect {
        Rect { x, y, w, h }
    }

    fn keys(boxes: &[Rect]) -> Vec<Key> {
        let bands = Bands::of(boxes.iter().copied());
        boxes.iter().map(|r| bands.cell(*r)).collect()
    }

    #[test]
    fn a_cell_of_an_earlier_row_reads_before_one_of_a_later_row_however_far_right_it_is() {
        // Rows one unit apart, the first row's cell two million units to the right of the second row's: a number made as
        // `y * 1e6 + x` puts it after (2,500,015 against 1,500,015).
        let k = keys(&[rect(2_000_000.0, 0.0, 30.0, 1.0), rect(0.0, 1.0, 30.0, 1.0)]);
        assert_ne!(k[0].major, k[1].major);
        assert!(k[0].cmp(&k[1]).is_lt());
        assert!(k[1].cmp(&k[0]).is_gt());
    }

    #[test]
    fn the_order_holds_at_the_extremes_of_the_numbers() {
        let big = f64::MAX / 4.0;
        let k = keys(&[
            rect(big, -big, 1.0, 1.0),
            rect(-big, 0.0, 1.0, 1.0),
            rect(big, 0.0, 1.0, 1.0),
            rect(0.0, big, 1.0, 1.0),
        ]);
        for pair in k.windows(2) {
            assert!(pair[0].cmp(&pair[1]).is_lt(), "{pair:?}");
        }
        // Equal keys are equal, and the order is the same both ways round.
        assert!(k[0].cmp(&k[0]).is_eq());
        assert!(k[3].cmp(&k[0]).is_gt());
    }

    #[test]
    fn a_number_that_is_not_one_makes_no_comparison_panic() {
        let nan = Key {
            major: f64::NAN,
            minor: 1.0,
        };
        let one = Key::mid(1.0);
        let _ = (nan.cmp(&one), one.cmp(&nan), nan.cmp(&nan));
        let bands =
            Bands::of([rect(f64::NAN, f64::NAN, 1.0, 1.0), rect(0.0, 0.0, 1.0, 1.0)].into_iter());
        let _ = bands.pointer((f64::NAN, f64::NAN));
        let _ = bands.cell(rect(f64::INFINITY, f64::NEG_INFINITY, 1.0, 1.0));
    }

    #[test]
    fn boxes_that_overlap_vertically_share_a_row_and_a_chain_of_them_too() {
        // 0 to 80 holds 10 to 30; 70 to 100 overlaps the first, 100 to 120 starts where the band ends.
        let k = keys(&[
            rect(0.0, 0.0, 10.0, 80.0),
            rect(20.0, 10.0, 10.0, 20.0),
            rect(40.0, 70.0, 10.0, 30.0),
            rect(60.0, 100.0, 10.0, 20.0),
        ]);
        assert_eq!([k[0].major, k[1].major, k[2].major], [0.0, 0.0, 0.0]);
        assert_eq!(k[3].major, 100.0);
    }

    #[test]
    fn the_pointer_in_a_gap_reads_before_the_row_under_it_and_after_the_row_above() {
        let boxes = [rect(0.0, 0.0, 10.0, 20.0), rect(0.0, 30.0, 10.0, 20.0)];
        let bands = Bands::of(boxes.iter().copied());
        let first = bands.cell(boxes[0]);
        let second = bands.cell(boxes[1]);
        let gap = bands.pointer((500.0, 25.0));
        assert!(first.cmp(&gap).is_lt() && gap.cmp(&second).is_lt());
        // Above every row nothing is before it, under the last one everything is.
        assert!(bands.pointer((5.0, -10.0)).cmp(&first).is_le());
        assert!(second.cmp(&bands.pointer((5.0, 500.0))).is_lt());
        // The bottom edge of a row is outside it, as everywhere a hit is judged.
        assert!(bands.pointer((5.0, 20.0)).cmp(&second).is_lt());
        assert!(first.cmp(&bands.pointer((5.0, 20.0))).is_lt());
    }

    #[test]
    fn no_cells_is_the_first_place() {
        assert_eq!(index_in_grid(&[], (1.0, 1.0)), 0);
    }
}
