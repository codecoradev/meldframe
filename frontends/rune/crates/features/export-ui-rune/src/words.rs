//! The words of the section: what a scale is called, and what a PNG would be, or why there is none, in a sentence. The numbers come
//! from the app layer's plan (`PngPlan`), the scales offered and the limit from `AppLimits`; this only words them.

use meldframe_app_model::{PngPlan, RasterSize};

/// What a person is shown for a scale: `0.5x`, `1x`, `3x`.
pub fn scale_label(scale: f64) -> String {
    format!("{scale}x")
}

/// What a segment of the scale is keyed by: the scale as a number (`0.5`, `1`).
pub fn scale_id(scale: f64) -> String {
    format!("{scale}")
}

/// The line when there is no plan.
pub const NOTHING: &str = "There is nothing to export.";

fn at(s: &RasterSize) -> String {
    format!("{} ({} × {} px)", scale_label(s.scale), s.width, s.height)
}

/// The plan in words: the file and its size in pixels, or the reason there is none, and for a frame that is too large for the scale
/// the largest scale that fits. `scales` are the scales offered, smallest first, and `max_pixels` the limit in pixels (width times height).
pub fn png_text(plan: &PngPlan, scales: &[f64], max_pixels: u64) -> String {
    match plan {
        PngPlan::Ready {
            file,
            width,
            height,
            ..
        } => format!("{file} · {width} × {height} px"),
        PngPlan::Refused { code, asked, fits } if code == "too_large" => {
            let side = (max_pixels as f64).sqrt().floor();
            let first = match asked {
                Some(a) => format!(
                    "At {} the image would be {} × {} px, more than the limit of {side} × {side} px in area.",
                    scale_label(a.scale),
                    a.width,
                    a.height
                ),
                None => {
                    format!("The image would be more than the limit of {side} × {side} px in area.")
                }
            };
            match (fits, scales.first(), scales.last()) {
                (Some(f), _, _) => format!("{first} The largest scale that fits is {}.", at(f)),
                (None, Some(low), Some(high)) => format!(
                    "{first} No scale from {} to {} fits this frame.",
                    scale_label(*low),
                    scale_label(*high)
                ),
                (None, _, _) => format!("{first} No scale fits this frame."),
            }
        }
        // `node_not_found` and `invalid_scale`: the frame is gone or has no size, or the scale is none of the offered: nothing to export.
        PngPlan::Refused { .. } => NOTHING.to_owned(),
    }
}
