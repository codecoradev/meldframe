//! Grid cells: the column and the row each child of a grid frame takes (`docs/grid-layout.md` section 5.1, step 1).
//!
//! The rule is the sparse, row by row auto-placement of CSS Grid Level 1 (section 8.5) for the cases the model can
//! write: a child with a whole `cell` that fits the columns goes where it says, in sibling order; every other child takes
//! the next free place of one cursor that only moves forward. Nothing here reads a size, so the result is a function of
//! the cells and the number of columns alone.

use meldframe_protocol::Cell;

/// The largest cell number or span the model allows (`meldframe_core::check::Limits`). A stored value past it, which only a
/// file that skipped the check can hold, is read as the bound, so no file can ask for billions of rows.
pub(super) const MAX_LINE: u32 = 256;

/// Where one flow child sits: the first column and row (from 0) and how many of each it covers (at least 1).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) struct Spot {
    pub col: usize,
    pub row: usize,
    pub cols: usize,
    pub rows: usize,
}

/// The spots of the flow children, in the order of the cells given, and the number of rows they occupy.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) struct Cells {
    pub spots: Vec<Spot>,
    pub rows: usize,
}

fn bound(n: u32) -> usize {
    n.clamp(1, MAX_LINE) as usize
}

/// The column and row (from 0) a cell names, when it names both and its span fits the `columns` columns.
fn explicit(cell: &Cell, columns: usize) -> Option<(usize, usize)> {
    let (col, row) = (cell.col?, cell.row?);
    let (col, row) = (bound(col), bound(row));
    (col - 1 + bound(cell.col_span) <= columns).then_some((col - 1, row - 1))
}

/// Whether the cell names a place that reaches past the last of `columns` columns (finding `grid_cell_outside`): the
/// child is then auto-placed with its span clamped.
pub(super) fn is_outside(cell: Option<&Cell>, columns: usize) -> bool {
    cell.is_some_and(|c| c.col.is_some() && c.row.is_some() && explicit(c, columns).is_none())
}

/// Mark the cells of `spot`, which lies inside the `columns` columns, as taken, growing the rows as needed.
fn take(taken: &mut Vec<Vec<bool>>, columns: usize, spot: Spot) {
    if taken.len() < spot.row + spot.rows {
        taken.resize(spot.row + spot.rows, vec![false; columns]);
    }
    for row in &mut taken[spot.row..spot.row + spot.rows] {
        row[spot.col..spot.col + spot.cols].fill(true);
    }
}

/// Whether every cell of the area is free. A row that does not exist yet is free.
fn is_free(taken: &[Vec<bool>], col: usize, row: usize, cols: usize, rows: usize) -> bool {
    taken
        .iter()
        .skip(row)
        .take(rows)
        .all(|r| r[col..col + cols].iter().all(|t| !t))
}

/// Place the children whose cells are `cells`, in that order (sibling order), in a grid of `columns` columns (at least 1).
pub(super) fn assign(cells: &[Option<Cell>], columns: usize) -> Cells {
    let columns = columns.max(1);
    let mut taken: Vec<Vec<bool>> = Vec::new();
    let mut spots: Vec<Option<Spot>> = vec![None; cells.len()];
    // Explicit cells first, in sibling order; they may overlap each other and are drawn both.
    for (slot, cell) in spots.iter_mut().zip(cells) {
        let Some(cell) = cell else { continue };
        if let Some((col, row)) = explicit(cell, columns) {
            let spot = Spot {
                col,
                row,
                cols: bound(cell.col_span),
                rows: bound(cell.row_span),
            };
            take(&mut taken, columns, spot);
            *slot = Some(spot);
        }
    }
    // The others, with one cursor that starts at row 1, column 1 and never goes back.
    let (mut col, mut row) = (0, 0);
    let mut out = Vec::with_capacity(cells.len());
    for (slot, cell) in spots.into_iter().zip(cells) {
        if let Some(spot) = slot {
            out.push(spot);
            continue;
        }
        let (cols, rows) = cell.map_or((1, 1), |c| {
            (bound(c.col_span).min(columns), bound(c.row_span))
        });
        loop {
            if col + cols > columns {
                col = 0;
                row += 1;
            } else if is_free(&taken, col, row, cols, rows) {
                break;
            } else {
                col += 1;
            }
        }
        let spot = Spot {
            col,
            row,
            cols,
            rows,
        };
        take(&mut taken, columns, spot);
        out.push(spot);
    }
    Cells {
        spots: out,
        rows: taken.len(),
    }
}
