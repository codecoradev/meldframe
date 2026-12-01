//! The report of the export: the properties it left out or approximated, and what it warns about, each a bordered list with its count.
//!
//! The words are the export's own sentences; the app layer made every one safe to show (rule U9), so a row is drawn as it came.

use crate::section::caption;
use crate::words::finding_rows;
use meldframe_app_model::ExportFinding;
use meldframe_ui_rune::bound::{self, Colour, HAIRLINE, Theme, colour, radius, size, space};
use rune::{El, ScrollSpec, col, el, row, text};

/// The most a report's list is high before it scrolls, in points (the web's `max-h-32`).
const REPORT_HEIGHT: f32 = 128.0;

/// One report: `title`, its count, a note on what it means and the rows. Nothing when there are no findings. `kind` and the identity
/// of a row make its key (`unsupported@on_text:t1`), so a row that moves keeps it.
pub(crate) fn report(
    theme: Theme,
    key: &'static str,
    kind: &'static str,
    title: &'static str,
    note: &'static str,
    list: &[ExportFinding],
) -> Option<El> {
    if list.is_empty() {
        return None;
    }
    let c = |role| colour(theme, role);
    let header = row()
        .w_full()
        .h(size::CONTROL_LG)
        .px(space::S3)
        .gap(space::S2)
        .center_y()
        .fill(c(Colour::Field))
        .child(
            text(title)
                .font(bound::text_style(
                    bound::font_size::SMALL,
                    bound::font_weight::SEMIBOLD,
                ))
                .color(c(Colour::TextStrong)),
        )
        .child(
            el().px(space::S2)
                .radius(radius::PILL)
                .border(HAIRLINE, c(Colour::Border))
                .fill(c(Colour::WarningBg))
                // The count is part of the region's name, so it stays out of the tree on its own.
                .a11y_hidden()
                .child(
                    text(list.len().to_string())
                        .key("count")
                        .font(bound::caption())
                        .color(c(Colour::Warning)),
                ),
        );
    // A long report scrolls in a list a few rows high, as the web copy's does.
    let mut rows = col()
        .w_full()
        .max_h(REPORT_HEIGHT)
        .scroll(ScrollSpec::default());
    for r in finding_rows(list) {
        rows = rows.child(
            col()
                .key(format!("{kind}@{}", r.identity))
                .w_full()
                .px(space::S3)
                .py(space::S2)
                .gap(space::S1)
                .border(HAIRLINE, c(Colour::Hairline))
                .child(
                    row()
                        .w_full()
                        .gap(space::S3)
                        .child(
                            text(r.node)
                                .key("node")
                                .font(bound::label_strong())
                                .color(c(Colour::TextStrong))
                                .truncate()
                                .min_w(0.0)
                                .shrink(),
                        )
                        .child(
                            text(r.code)
                                .key("code")
                                .font(bound::mono())
                                .color(c(Colour::Warning)),
                        ),
                )
                .child(
                    text(r.message)
                        .key("message")
                        .font(bound::text_style(
                            bound::font_size::SMALL,
                            bound::font_weight::REGULAR,
                        ))
                        .color(c(Colour::TextSecondary))
                        .wrap()
                        .w_full(),
                ),
        );
    }
    Some(
        col()
            .key(key)
            .role("region")
            .label(format!("{title}: {}", list.len()))
            .w_full()
            .radius(radius::MD)
            .border(HAIRLINE, c(Colour::Border))
            .child(header)
            .child(
                text(note)
                    .key("note")
                    .font(caption())
                    .color(c(Colour::TextMuted))
                    .px(space::S3)
                    .py(space::S1),
            )
            .child(rows),
    )
}
