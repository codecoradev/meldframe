//! The track lists of a grid frame (`docs/import-html.md` section 13): `grid-template-columns` and `-rows` read into
//! the model's tracks, a fixed size, a share of the free space (fill) or the content (hug). What the export writes
//! (`120px`, `minmax(0,<w>fr)`, `max-content`) is read as it is; a bare `fr`, `auto`, `min-content`, a length in
//! `rem` or `em` and a `repeat(<count>, ...)` are the same layout in other words and are read, the first four listed
//! as converted. The list is taken whole or not at all: a track the model cannot hold (a percentage, `fit-content()`,
//! a `minmax()` with a minimum, line names, `auto-fill`) or a bound it passes (24 tracks, a share of 1 to 100, a fixed
//! size of 0 to 100,000 px) refuses the list with its code and leaves the frame one fill column and hug rows, so no
//! track is ever guessed and no node the check refuses is written.

use super::notes::Notes;
use crate::css::Style;
use crate::css::value::{Unit, has_top_level_comma, length, words};
use meldframe_protocol::{Track, TrackKind};

/// The most tracks on an axis (`meldframe_core::check::Limits::max_grid_tracks`).
const MAX_TRACKS: usize = 24;
const MAX_SHARE: f64 = 100.0;
const MAX_FIXED: f64 = 100_000.0;
/// The longest number that is read: more digits than any bound of the model could hold.
const MAX_DIGITS: usize = 40;

/// The list of one axis, and whether it was refused.
#[derive(Default)]
pub(super) struct Axis {
    pub list: Vec<Track>,
    pub refused: bool,
}

/// Why a list is not read: each has its own stable code.
enum Why {
    TooMany,
    Range,
    Negative,
    Model,
    Unreadable,
}

impl Why {
    fn code(&self) -> &'static str {
        match self {
            Why::TooMany => "refused_too_many",
            Why::Range => "refused_out_of_range",
            Why::Negative => "refused_negative",
            Why::Model => "refused_not_modelled",
            Why::Unreadable => "refused_unreadable",
        }
    }
}

/// A plain decimal number: an optional sign, digits and at most one point. No exponent, no `NaN`, nothing that is not
/// finite.
fn number(s: &str) -> Option<f64> {
    let digits = s.strip_prefix(['-', '+']).unwrap_or(s);
    let ok = !digits.is_empty()
        && digits.len() <= MAX_DIGITS
        && digits.bytes().all(|b| b.is_ascii_digit() || b == b'.')
        && digits.bytes().filter(|b| *b == b'.').count() <= 1
        && digits.bytes().any(|b| b.is_ascii_digit());
    ok.then(|| s.parse::<f64>().ok()).flatten()
}

fn hug() -> Track {
    Track {
        kind: TrackKind::Hug,
        size: None,
    }
}

/// A share of the free space: 1 to 100, written as no size when it is 1.
fn share(v: f64) -> Result<Track, Why> {
    if v < 0.0 {
        return Err(Why::Negative);
    }
    if !(1.0..=MAX_SHARE).contains(&v) {
        return Err(Why::Range);
    }
    Ok(Track {
        kind: TrackKind::Fill,
        size: (v != 1.0).then_some(v),
    })
}

/// One track and whether it was written the way the export writes it.
fn track(word: &str, s: &Style) -> Result<(Track, bool), Why> {
    let low = word.to_ascii_lowercase();
    match low.as_str() {
        "max-content" => return Ok((hug(), true)),
        "auto" | "min-content" => return Ok((hug(), false)),
        "subgrid" | "masonry" => return Err(Why::Model),
        _ => {}
    }
    if low.starts_with("fit-content(") || low.starts_with('[') || low.ends_with('%') {
        return Err(Why::Model);
    }
    if let Some(inner) = low
        .strip_prefix("minmax(")
        .and_then(|r| r.strip_suffix(')'))
    {
        let (min, max) = inner.split_once(',').ok_or(Why::Unreadable)?;
        let share_of = max.trim().strip_suffix("fr").ok_or(Why::Model)?;
        if !matches!(min.trim(), "0" | "0px") {
            return Err(Why::Model);
        }
        return share(number(share_of).ok_or(Why::Unreadable)?).map(|t| (t, true));
    }
    if let Some(v) = low.strip_suffix("fr") {
        return share(number(v).ok_or(Why::Unreadable)?).map(|t| (t, false));
    }
    let l = length(word, s.font_size, s.rem).ok_or(Why::Unreadable)?;
    if !l.px.is_finite() {
        return Err(Why::Unreadable);
    }
    if l.px < 0.0 {
        return Err(Why::Negative);
    }
    if l.px > MAX_FIXED {
        return Err(Why::Range);
    }
    let t = Track {
        kind: TrackKind::Fixed,
        size: Some(l.px),
    };
    Ok((t, l.unit == Unit::Px))
}

/// The count and the tracks of `repeat(<count>, <tracks>)`, `inner` being what is between the parentheses.
fn repeat(inner: &str) -> Result<(u64, Vec<&str>), Why> {
    let (count, rest) = inner.split_once(',').ok_or(Why::Unreadable)?;
    let count = count.trim();
    if count.eq_ignore_ascii_case("auto-fill") || count.eq_ignore_ascii_case("auto-fit") {
        return Err(Why::Model);
    }
    if count.is_empty() || !count.bytes().all(|b| b.is_ascii_digit()) {
        return Err(Why::Unreadable);
    }
    // A count too long for a number is larger than any bound.
    let count = count.parse::<u64>().unwrap_or(u64::MAX);
    let list = words(rest);
    if count == 0 || list.is_empty() {
        return Err(Why::Unreadable);
    }
    if list
        .iter()
        .any(|w| w.to_ascii_lowercase().starts_with("repeat("))
    {
        return Err(Why::Model);
    }
    Ok((count, list))
}

/// The text of a track as the export writes it.
fn written(t: &Track) -> String {
    match (t.kind, t.size) {
        (TrackKind::Fixed, px) => format!("{}px", px.unwrap_or(0.0)),
        (TrackKind::Fill, w) => format!("minmax(0,{}fr)", w.unwrap_or(1.0)),
        (TrackKind::Hug, _) => "max-content".into(),
    }
}

/// The tracks of one list and whether any was written in other words than the export's.
fn list(value: &str, s: &Style) -> Result<(Vec<Track>, bool), Why> {
    if has_top_level_comma(value) {
        return Err(Why::Unreadable);
    }
    let (mut out, mut converted) = (Vec::new(), false);
    for w in words(value) {
        let low = w.to_ascii_lowercase();
        if low.starts_with("repeat(") && low.ends_with(')') {
            // `repeat(` and `)` are ASCII, so these are character boundaries of `w` too.
            let (count, tracks) = repeat(&w[7..w.len() - 1])?;
            let one: Vec<(Track, bool)> = tracks
                .into_iter()
                .map(|t| track(t, s))
                .collect::<Result<_, _>>()?;
            let total = usize::try_from(count)
                .unwrap_or(usize::MAX)
                .saturating_mul(one.len());
            if out.len().saturating_add(total) > MAX_TRACKS {
                return Err(Why::TooMany);
            }
            converted |= one.iter().any(|(_, exact)| !exact);
            for _ in 0..count {
                out.extend(one.iter().map(|(t, _)| *t));
            }
        } else {
            let (t, exact) = track(w, s)?;
            if out.len() >= MAX_TRACKS {
                return Err(Why::TooMany);
            }
            converted |= !exact;
            out.push(t);
        }
    }
    Ok((out, converted))
}

/// `grid-template-columns` or `grid-template-rows`: the list, empty when there is none (`none` or nothing) or when it
/// was refused and listed.
pub(super) fn read(s: &Style, n: &mut Notes, prop: &str) -> Axis {
    let Some(raw) = s.get(prop).map(str::trim) else {
        return Axis::default();
    };
    if raw.is_empty() || raw.eq_ignore_ascii_case("none") {
        return Axis::default();
    }
    match list(raw, s) {
        Ok((list, converted)) => {
            if converted {
                let to: Vec<String> = list.iter().map(written).collect();
                n.change(prop, raw, &to.join(" "));
            }
            Axis {
                list,
                refused: false,
            }
        }
        Err(why) => {
            n.lose(prop, raw, why.code());
            Axis {
                list: Vec::new(),
                refused: true,
            }
        }
    }
}
