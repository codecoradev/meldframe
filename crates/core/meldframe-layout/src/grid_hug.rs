//! Hug tracks: how large a hug column or row is, from the children that start in it and from the children that span it
//! (`docs/grid-layout.md` section 5.1, step 2).
//!
//! The rule reads sizes and track kinds only, so it does the same for columns and for rows.
//!
//! A hug track starts at the largest outer size among the children that start in it and cover that one track. A child
//! that covers two or more tracks and crosses no fill track then raises the hug tracks it crosses, shortest spans first.
//! With one hug track under the span this is "that track takes the whole extra", which the contract promises; with two or
//! more it is the simple rule below, which matched Chromium on every random case with one hug track and failed on 6 of
//! 9,000 with more, so it is outside the promise (section 5.5) and has the finding `span_over_hug`.

use meldframe_protocol::TrackKind;

/// A track as sizing reads it: its kind and the fixed size or the fill weight.
#[derive(Debug, Clone, Copy)]
pub(super) struct Spec {
    pub kind: TrackKind,
    pub size: f64,
}

/// What one child asks of the tracks it covers on an axis: the first track, how many it covers, and its outer size (its
/// size plus its margins on that axis; a fill child counts at its stored size, rule G6 b).
#[derive(Debug, Clone, Copy)]
pub(super) struct Ask {
    pub start: usize,
    pub count: usize,
    pub outer: f64,
}

/// Whether a child that covers `count` tracks from `start` can have anything to say about hug tracks: it covers one. A
/// child that crosses a fill track says nothing to them (`hug_sizes`), but its size is asked for all the same.
pub(super) fn asks_hug(kinds: &[TrackKind], start: usize, count: usize) -> bool {
    kinds[start..start + count].contains(&TrackKind::Hug)
}

/// The size of every hug track of `specs` (0 for a track that is not hug), from the `asks` of the children, with `gap`
/// between tracks. A fixed track counts at its size in what a span already covers.
pub(super) fn hug_sizes(specs: &[Spec], gap: f64, asks: &[Ask]) -> Vec<f64> {
    let n = specs.len();
    let mut size = vec![0.0_f64; n];
    // A track that has a child of its own cannot grow within its limit, the largest contribution that child made; a track
    // with none has no limit.
    let mut limited = vec![false; n];
    for a in asks.iter().filter(|a| a.count == 1) {
        if specs[a.start].kind == TrackKind::Hug {
            size[a.start] = size[a.start].max(a.outer);
            limited[a.start] = true;
        }
    }
    let mut spans: Vec<&Ask> = asks.iter().filter(|a| a.count >= 2).collect();
    spans.sort_by_key(|a| a.count);
    for group in spans.chunk_by(|a, b| a.count == b.count) {
        // Every child of a group asks from the sizes the group began with; a track grows by the largest ask, not the sum.
        let mut growth = vec![0.0_f64; n];
        for a in group {
            let covered = a.start..a.start + a.count;
            if specs[covered.clone()]
                .iter()
                .any(|s| s.kind == TrackKind::Fill)
            {
                continue;
            }
            let hugs: Vec<usize> = covered
                .clone()
                .filter(|&t| specs[t].kind == TrackKind::Hug)
                .collect();
            if hugs.is_empty() {
                continue;
            }
            let have: f64 = covered
                .map(|t| match specs[t].kind {
                    TrackKind::Fixed => specs[t].size,
                    _ => size[t],
                })
                .sum::<f64>()
                + gap * (a.count - 1) as f64;
            let extra = (a.outer - have).max(0.0);
            if extra <= 0.0 {
                continue;
            }
            // The tracks with no limit take it equally; when every track has one, they all take it equally.
            let free: Vec<usize> = hugs.iter().copied().filter(|&t| !limited[t]).collect();
            let takers = if free.is_empty() { &hugs } else { &free };
            let each = extra / takers.len() as f64;
            for &t in takers {
                growth[t] = growth[t].max(each);
            }
        }
        for (s, g) in size.iter_mut().zip(growth) {
            *s += g;
        }
    }
    size
}
