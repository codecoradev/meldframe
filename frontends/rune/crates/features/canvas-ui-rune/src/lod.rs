//! The level of detail of the texts: a text that would be drawn under [`MIN_TEXT_PX`] pixels high is not an element at all. Rune lays
//! out and shapes every text element on every frame, so a file of thousands of texts seen from far away (where none is legible)
//! would cost most of a frame for ink nobody can read; zoomed out, nothing is lost but a grey smudge.
//!
//! The rule is a function of the zoom and of the sizes the scene holds, and it changes the scene only when it changes which texts
//! are drawn: the zoom is read in steps of a quarter of an octave (the smallest drawn size is a step edge at or under what the zoom
//! asks, so every text left out is under [`MIN_TEXT_PX`] and some drawn ones are a little under it), and the held scene is built again
//! only when the number of distinct font sizes below the edge changes. A pan never changes it, and a zoom that crosses no size does
//! not either, so the camera stays a transform of the held scene except for the few zoom levels at which a size drops out or comes
//! back.

use crate::rich::sized;
use meldframe_render::{Paint, PaintedBox};

/// The height, in screen pixels, under which a text is not drawn. Chosen as the least that is still a mark of a line of text: under
/// it Inter is a smudge of 2 to 3 pixels, and the web canvas's text is as unreadable.
pub(crate) const MIN_TEXT_PX: f64 = 3.0;
/// How many steps of the zoom there are in an octave.
const STEPS: f64 = 4.0;

/// The least font size, in the scene's units, that is drawn as text at `zoom`: the step edge at or under `MIN_TEXT_PX / zoom`. A zoom
/// that is not a positive number leaves nothing out.
pub(crate) fn min_font(zoom: f64) -> f64 {
    if !(zoom.is_finite() && zoom > 0.0) {
        return 0.0;
    }
    let need = MIN_TEXT_PX / zoom;
    if !(need.is_finite() && need > 0.0) {
        return 0.0;
    }
    2f64.powf((need.log2() * STEPS).floor() / STEPS)
}

/// The distinct font sizes of the texts of a scene, least first.
pub(crate) fn text_sizes(boxes: &[PaintedBox]) -> Vec<f64> {
    let mut sizes: Vec<f64> = boxes
        .iter()
        .filter(|b| b.paint == Paint::Text && sized(b.font_size))
        .map(|b| b.font_size)
        .collect();
    sizes.sort_by(f64::total_cmp);
    sizes.dedup();
    sizes
}

/// How many of `sizes` (sorted) are under `min`: what the held scene leaves out. The scene is built again when this changes.
pub(crate) fn omitted(sizes: &[f64], min: f64) -> usize {
    sizes.partition_point(|s| *s < min)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_least_size_is_a_step_edge_at_or_under_what_the_zoom_asks() {
        for zoom in [0.01, 0.1, 0.25, 0.3, 0.5, 1.0, 2.0, 8.0] {
            let min = min_font(zoom);
            let need = MIN_TEXT_PX / zoom;
            assert!(min <= need * (1.0 + 1e-12), "{zoom}: {min} over {need}");
            assert!(
                min > need * 2f64.powf(-1.0 / STEPS) * (1.0 - 1e-12),
                "{zoom}: {min} is more than a step under {need}"
            );
        }
    }

    #[test]
    fn a_zoom_that_is_not_a_zoom_leaves_nothing_out() {
        for zoom in [f64::NAN, f64::INFINITY, 0.0, -1.0] {
            assert_eq!(min_font(zoom), 0.0, "{zoom}");
        }
    }

    #[test]
    fn the_count_of_sizes_left_out_changes_only_where_a_size_is_crossed() {
        let sizes = [8.0, 16.0];
        assert_eq!(omitted(&sizes, min_font(1.0)), 0);
        assert_eq!(omitted(&sizes, min_font(0.5)), 0);
        assert_eq!(omitted(&sizes, min_font(0.3)), 1);
        assert_eq!(omitted(&sizes, min_font(0.25)), 1);
        assert_eq!(omitted(&sizes, min_font(0.1)), 2);
    }
}
