//! The words of the section and the dialog: what a scale is called, what a PNG would be or why there is none, a size, why there is no
//! file, what waits for a review and what a failed copy or save says.
//!
//! The numbers come from the app layer (the plan, the scales and the limit, the dialog's sizes and report); this only words them.

use crate::state::Shown;
use meldframe_app_model::{ExportDialog, ExportFinding, ExportFormat, PngPlan, RasterSize};
use meldframe_io_core::IoError;
use std::collections::HashMap;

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

/// What the PNG controls say in the browser build, where the frame cannot be drawn to an image yet: the toolkit's offscreen readback
/// is a blocking call that a page cannot make, and nothing else draws a frame at a scale. The HTML is the way to take the frame out.
pub const NO_PNG_IN_BROWSER: &str =
    "PNG export is not available in the browser yet. Copy or save the HTML instead.";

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

// -- the dialog --

/// How many lines of the file the preview draws, and how many characters of a line: Copy and Save take all of it.
pub const PREVIEW_LINES: usize = 400;
pub const PREVIEW_LINE_CHARS: usize = 400;

/// The first lines of a file for the preview, how many it has, and whether a line was shortened.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Preview {
    pub lines: Vec<String>,
    pub total: usize,
    pub shortened: bool,
}

/// The first [`PREVIEW_LINES`] lines (no empty line for a final line break), each at most [`PREVIEW_LINE_CHARS`] characters.
pub fn preview_of(text: &str) -> Preview {
    let all: Vec<&str> = if text.is_empty() {
        Vec::new()
    } else {
        text.strip_suffix('\n')
            .unwrap_or(text)
            .split('\n')
            .collect()
    };
    let mut shortened = false;
    let lines = all
        .iter()
        .take(PREVIEW_LINES)
        .map(|l| {
            if l.chars().count() > PREVIEW_LINE_CHARS {
                shortened = true;
                let cut: String = l.chars().take(PREVIEW_LINE_CHARS).collect();
                format!("{cut}…")
            } else {
                (*l).to_owned()
            }
        })
        .collect();
    Preview {
        lines,
        total: all.len(),
        shortened,
    }
}

/// The file the dialog shows, copies and saves: its name, its text, its media type and its size. The stylesheet of the Tailwind form
/// is saved under the name the document links, which the app layer gives (`css_file`); plain CSS has no second file.
#[derive(Debug, Clone, Copy)]
pub struct File<'a> {
    pub name: &'a str,
    pub text: &'a str,
    pub mime: &'static str,
    pub bytes: Option<usize>,
}

pub fn file_of(d: &ExportDialog, shown: Shown) -> File<'_> {
    if shown == Shown::Css && d.format == ExportFormat::Tailwind {
        File {
            name: &d.css_file,
            text: &d.css,
            mime: "text/css",
            bytes: d.css_bytes,
        }
    } else {
        File {
            name: &d.html_file,
            text: &d.html,
            mime: "text/html",
            bytes: d.html_bytes,
        }
    }
}

/// A size in words, to a tenth of a KiB or MiB (a size that rounds to 1,024.0 KiB reads 1.0 MiB). `None`, which the app layer says when
/// there is no file, is said and never drawn as 0 bytes.
pub fn size_text(bytes: Option<usize>) -> String {
    let Some(b) = bytes else {
        return "Unknown size".to_owned();
    };
    let tenths = |unit: usize| (b * 10 + unit / 2) / unit;
    let (kib, mib) = (tenths(1024), tenths(1024 * 1024));
    if b >= 1024 * 1024 || kib >= 10_240 {
        format!("{}.{} MiB", mib / 10, mib % 10)
    } else if b >= 1024 {
        format!("{}.{} KiB", kib / 10, kib % 10)
    } else if b == 1 {
        "1 byte".to_owned()
    } else {
        format!("{b} bytes")
    }
}

/// Why there is no file, in words; none when there is one.
pub fn error_text(d: &ExportDialog) -> Option<String> {
    let code = d.error.as_deref()?;
    Some(if code == "E_EXPORT_TOO_LARGE" {
        let would = d
            .counted_bytes
            .map_or_else(|| "of a size not known".to_owned(), |b| size_text(Some(b)));
        format!(
            "This frame is too large to export as HTML: the output would be {would} and the limit is {}. Select a smaller frame.",
            size_text(Some(d.limit))
        )
    } else {
        format!("This frame could not be exported ({code}).")
    })
}

/// The note above the buttons when agent work is waiting for a review; none when nothing is. A count the app layer does not know (the
/// list of batches has not loaded) is said as unknown and never read as nothing waiting.
pub fn review_text(unreviewed: Option<u32>) -> Option<String> {
    match unreviewed {
        None => Some("It is not known whether agent work is waiting for a review: the list of batches has not loaded. Export anyway or review first.".to_owned()),
        Some(0) => None,
        Some(n) => Some(format!(
            "{n} {} not reviewed yet. Export anyway or review first.",
            if n == 1 { "batch is" } else { "batches are" }
        )),
    }
}

/// One row of the report: the node (its name, else its id, else "This file"), the stable code and the explanation, which the app layer
/// made safe to show.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FindingRow {
    /// What the row is: the code and the node's id, never its place. The second finding with the same code and node reads
    /// `code~2:node`, the third `code~3:node` (the export can say the same thing twice: `unresolved_binding` for a fill and for a
    /// stroke, or a `missing_value` with no node for two variables). A code has no `:` or `~`, so no node id can make two rows alike.
    /// When a finding with the same code and node is added above, the rows below it that share them move up one ordinal.
    pub identity: String,
    pub node: String,
    pub code: String,
    pub message: String,
}

pub fn finding_rows(list: &[ExportFinding]) -> Vec<FindingRow> {
    let mut seen: HashMap<(&str, &str), usize> = HashMap::new();
    list.iter()
        .map(|f| {
            let node = f.node.as_deref().unwrap_or("");
            let n = seen.entry((f.code.as_str(), node)).or_insert(0);
            *n += 1;
            FindingRow {
                identity: if *n == 1 {
                    format!("{}:{node}", f.code)
                } else {
                    format!("{}~{n}:{node}", f.code)
                },
                node: f
                    .node_name
                    .clone()
                    .filter(|n| !n.is_empty())
                    .or_else(|| f.node.clone())
                    .filter(|n| !n.is_empty())
                    .unwrap_or_else(|| "This file".to_owned()),
                code: f.code.clone(),
                message: f.message.clone(),
            }
        })
        .collect()
}

/// What a failed copy says, by why it failed.
pub fn copy_failed(e: IoError) -> &'static str {
    match e {
        IoError::Unavailable => "There is no clipboard to copy to.",
        IoError::Refused => "The clipboard did not allow copying.",
        IoError::Failed => "Copying did not work.",
    }
}

/// What a failed save says, by why it failed.
pub fn save_failed(e: IoError) -> &'static str {
    match e {
        IoError::Unavailable => "There is no file dialog to save with.",
        IoError::Refused => "The file dialog did not allow saving.",
        IoError::Failed => "The file could not be saved.",
    }
}
