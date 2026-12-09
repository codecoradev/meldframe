//! The place of a grid item (`docs/import-html.md` section 13): `grid-column` and `grid-row`, as the `-start` and `-end`
//! longhands the cascade gives, read into the model's `cell`. A line is a number from 1, `span <n>` is a count and
//! `auto` is nothing; a start and an end are a start and a span, with the end before the start swapped and the same
//! line twice one track. A cell needs a line on both axes, so a child that names a line on one only is auto-placed
//! (its lines are listed as converted, its spans kept); a child that names none, or only spans, has the spans and no
//! lines. A line or a span the model cannot number (negative, zero, past 256, not a whole number, a name, two spans)
//! is listed with its code and the axis is auto-placed. Numbers are read as digits only and saturate, so a number
//! of any length is out of range and never wraps.

use super::notes::Notes;
use crate::css::Style;
use crate::css::value::words;
use meldframe_protocol::Cell;

/// The largest line or span the model holds (`meldframe_core::check::Limits`).
const MAX_LINE: u64 = 256;

#[derive(Clone, Copy)]
enum Line {
    Auto,
    At(u64),
    Span(u64),
}

/// What an axis asks for.
#[derive(Clone, Copy)]
enum Want {
    Nothing,
    Span(u64),
    Line { start: u64, span: u64 },
}

enum Bad {
    Negative,
    Syntax,
    Range,
}

impl Bad {
    fn code(&self) -> &'static str {
        match self {
            Bad::Negative => "refused_negative",
            Bad::Syntax => "refused_grid_line",
            Bad::Range => "refused_out_of_range",
        }
    }
}

/// A whole number from its digits, saturating at the largest `u64`.
fn digits(w: &str) -> Option<u64> {
    (!w.is_empty() && w.bytes().all(|b| b.is_ascii_digit()))
        .then(|| w.parse::<u64>().unwrap_or(u64::MAX))
}

fn line(raw: &str) -> Result<Line, Bad> {
    let low = raw.trim().to_ascii_lowercase();
    match words(&low).as_slice() {
        ["auto"] => Ok(Line::Auto),
        [n] => match digits(n) {
            Some(0) => Err(Bad::Syntax),
            Some(v) => Ok(Line::At(v)),
            None if n.strip_prefix('-').is_some_and(|r| digits(r).is_some()) => Err(Bad::Negative),
            None => Err(Bad::Syntax),
        },
        ["span", n] => match digits(n) {
            Some(0) | None => Err(Bad::Syntax),
            Some(v) => Ok(Line::Span(v)),
        },
        _ => Err(Bad::Syntax),
    }
}

/// A start and an end line as what they ask for.
fn want(start: Line, end: Line) -> Result<Want, Bad> {
    let (start, span) = match (start, end) {
        (Line::Auto, Line::Auto) => return Ok(Want::Nothing),
        (Line::Span(_), Line::Span(_)) => return Err(Bad::Syntax),
        (Line::Span(n), Line::Auto) | (Line::Auto, Line::Span(n)) => {
            return in_range(Want::Span(n));
        }
        (Line::At(a), Line::Auto) => (a, 1),
        (Line::At(a), Line::Span(n)) => (a, n),
        (Line::At(a), Line::At(b)) => (a.min(b), a.abs_diff(b).max(1)),
        (Line::Span(n), Line::At(b)) if b > n => (b - n, n),
        (Line::Auto, Line::At(b)) if b > 1 => (b - 1, 1),
        _ => return Err(Bad::Syntax),
    };
    in_range(Want::Line { start, span })
}

fn in_range(w: Want) -> Result<Want, Bad> {
    let ok = |n: u64| (1..=MAX_LINE).contains(&n);
    match w {
        Want::Span(n) if !ok(n) => Err(Bad::Range),
        Want::Line { start, span } if !ok(start) || !ok(span) => Err(Bad::Range),
        w => Ok(w),
    }
}

/// One axis from its two longhands. A refusal is listed under `name` and the axis asks for nothing.
fn axis(s: &Style, n: &mut Notes, name: &str, starts: &str, ends: &str) -> Want {
    let (a, b) = (s.get(starts).map(str::trim), s.get(ends).map(str::trim));
    if a.is_none() && b.is_none() {
        return Want::Nothing;
    }
    let (a, b) = (a.unwrap_or("auto"), b.unwrap_or("auto"));
    let read = line(a).and_then(|x| line(b).and_then(|y| want(x, y)));
    read.unwrap_or_else(|bad| {
        let shown = if b.eq_ignore_ascii_case("auto") {
            a.to_owned()
        } else {
            format!("{a} / {b}")
        };
        n.lose(name, &shown, bad.code());
        Want::Nothing
    })
}

fn span_of(w: Want) -> u32 {
    match w {
        Want::Nothing => 1,
        Want::Span(n) | Want::Line { span: n, .. } => n as u32,
    }
}

/// The cell of an item from its `grid-column` and `grid-row`: `None` when it asks for nothing the model keeps.
pub(super) fn read(s: &Style, n: &mut Notes) -> Option<Cell> {
    let col = axis(s, n, "grid-column", "grid-column-start", "grid-column-end");
    let row = axis(s, n, "grid-row", "grid-row-start", "grid-row-end");
    if let (Want::Line { start: c, .. }, Want::Line { start: r, .. }) = (col, row) {
        return Some(Cell {
            col: Some(c as u32),
            row: Some(r as u32),
            col_span: span_of(col),
            row_span: span_of(row),
        });
    }
    // A cell needs both lines: a line on one axis only is given up, the item is placed by the browser's cursor, and its
    // spans stay.
    for (w, name) in [(col, "grid-column"), (row, "grid-row")] {
        if let Want::Line { start, .. } = w {
            n.change(
                name,
                &format!("line {start}"),
                "auto-placed: a cell needs a line on both axes",
            );
        }
    }
    let (col_span, row_span) = (span_of(col), span_of(row));
    (col_span > 1 || row_span > 1).then_some(Cell {
        col: None,
        row: None,
        col_span,
        row_span,
    })
}
