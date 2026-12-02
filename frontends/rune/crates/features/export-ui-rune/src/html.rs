//! The HTML tab of the dialog: the style and the file, the size, the preview with its line numbers, the notes, the report, the note
//! about a review, the line the last copy or save said, and Close, Copy and Save.

use crate::report::report;
use crate::section::caption;
use crate::state::{Shown, View};
use crate::words::{error_text, file_of, preview_of, review_text, size_text};
use crate::{Out, Send, keys};
use meldframe_app_model::{ExportDialog, ExportFormat};
use meldframe_ui_rune::bound::{self, Colour, HAIRLINE, Theme, colour, radius, space};
use meldframe_ui_rune::controls::{Button, Kit, Segment, Segmented, Size, Variant};
use rune::{El, col, el, row, text};
use std::rc::Rc;

/// The height of the preview, in points (the web's `h-72`).
const PREVIEW_HEIGHT: f32 = 288.0;

pub(crate) fn html_tab<S: 'static>(
    theme: Theme,
    k: &Kit,
    d: &ExportDialog,
    view: &View,
    unreviewed: Option<u32>,
    send: &Send<S>,
) -> (El, El) {
    let c = |role| colour(theme, role);
    let tailwind = d.format == ExportFormat::Tailwind;
    let problem = error_text(d);
    // A plain CSS form has the stylesheet inside the HTML and no second file: `file_of` shows the HTML for it, whatever was chosen.
    let file = file_of(d, view.shown);

    let to = Rc::clone(send);
    let style = Segmented::new(
        keys::STYLE,
        "Style",
        vec![
            Segment::new("tailwind", "Tailwind"),
            Segment::new("css", "Plain CSS"),
        ],
        Some(if tailwind { "tailwind" } else { "css" }),
    )
    .on_select(move |s: &mut S, id: &str| {
        let format = if id == "css" {
            ExportFormat::Css
        } else {
            ExportFormat::Tailwind
        };
        to(s, Out::Format(format));
    })
    .build(k);

    let mut body = col()
        .key(keys::HTML_TAB)
        .w_full()
        .gap(space::S3)
        .child(style);
    if tailwind && problem.is_none() {
        let to = Rc::clone(send);
        body = body.child(
            Segmented::new(
                keys::FILE,
                "File",
                vec![
                    Segment::new("html", "HTML"),
                    Segment::new("css", d.css_file.clone()),
                ],
                Some(if view.shown == Shown::Css {
                    "css"
                } else {
                    "html"
                }),
            )
            .on_select(move |s: &mut S, id: &str| {
                let shown = if id == "css" { Shown::Css } else { Shown::Html };
                to(s, Out::Shown(shown));
            })
            .build(k),
        );
    }
    match &problem {
        Some(words) => {
            body = body.child(
                row()
                    .key(keys::ERROR)
                    .role("alert")
                    .w_full()
                    .px(space::S3)
                    .py(space::S2)
                    .radius(radius::MD)
                    .fill(c(Colour::DangerBg))
                    .child(
                        text(words.clone())
                            .key("text")
                            .font(bound::label())
                            .color(c(Colour::DangerText))
                            .wrap()
                            .w_full(),
                    ),
            );
        }
        None => body = body.children(preview(theme, d, &file, tailwind)),
    }
    body = body
        .children(report(
            theme,
            keys::UNSUPPORTED,
            "unsupported",
            "Unsupported properties",
            "Left out or approximated. Your file is unchanged.",
            &d.unsupported,
        ))
        .children(report(
            theme,
            keys::WARNINGS,
            "warning",
            "Warnings",
            "Your file is unchanged.",
            &d.warnings,
        ));
    let mut footer = col().key(keys::FOOTER).w_full().gap(space::S3);
    if let Some(words) = review_text(unreviewed) {
        let to = Rc::clone(send);
        footer = footer.child(
            row()
                .key(keys::REVIEW)
                .role("status")
                .w_full()
                .px(space::S3)
                .py(space::S2)
                .gap(space::S3)
                .center_y()
                .radius(radius::MD)
                .fill(c(Colour::ReviewBg))
                .child(
                    el().key("dot")
                        .w(8.0)
                        .h(8.0)
                        .radius(radius::PILL)
                        .fill(c(Colour::Agent1))
                        .a11y_hidden(),
                )
                .child(
                    text(words)
                        .key("text")
                        .font(bound::label())
                        .color(c(Colour::ReviewText))
                        .wrap()
                        .grow(1.0)
                        .min_w(0.0),
                )
                .child(
                    Button::new(keys::REVIEW_OPEN, "Review")
                        .size(Size::Small)
                        .on_press(move |s: &mut S| to(s, Out::Review))
                        .build(k),
                ),
        );
    }
    // The line of the last copy or save: a status region that is always on the page, so the line is put into it and announced.
    let (said, ink) = match &view.said {
        Some(s) => (
            s.text.clone(),
            if s.ok {
                Colour::TextMuted
            } else {
                Colour::Danger
            },
        ),
        None => (String::new(), Colour::TextMuted),
    };
    let mut line = col().key(keys::SAID).role("status").w_full();
    if !said.is_empty() {
        line = line.child(
            text(said)
                .key("text")
                .font(bound::label())
                .color(c(ink))
                .wrap()
                .w_full(),
        );
    }
    let close = Rc::clone(send);
    let copy = Rc::clone(send);
    let save = Rc::clone(send);
    // The same test as the host's gate (`ExportUi::file`): no error and a file text that is not empty.
    let ok = problem.is_none() && !file.text.is_empty();
    footer = footer.child(line).child(
        row()
            .w_full()
            .gap(space::S2)
            .justify_end()
            .child(
                Button::new(keys::CLOSE, "Close")
                    .on_press(move |s: &mut S| {
                        close(s, Out::Action(meldframe_app_model::Action::CloseExport {}))
                    })
                    .build(k),
            )
            .child(
                Button::new(keys::COPY, "Copy")
                    .disabled(!ok)
                    .on_press(move |s: &mut S| copy(s, Out::Copy))
                    .build(k),
            )
            .child(
                Button::new(keys::SAVE, "Save…")
                    .variant(Variant::Primary)
                    .disabled(!ok)
                    .on_press(move |s: &mut S| save(s, Out::Save))
                    .build(k),
            ),
    );
    (body, footer)
}

/// The size, the preview of the file and the notes under it.
fn preview(
    theme: Theme,
    d: &ExportDialog,
    file: &crate::words::File<'_>,
    tailwind: bool,
) -> Vec<El> {
    let c = |role| colour(theme, role);
    let p = preview_of(file.text);
    let number_width = 48.0;
    let mut code = col()
        .key(keys::CODE)
        .role("region")
        .label(format!("{} preview", file.name))
        .focusable(true)
        .w_full()
        .h(PREVIEW_HEIGHT)
        .py(space::S2)
        .radius(radius::MD)
        .fill(c(Colour::Sidebar))
        .border(HAIRLINE, c(Colour::Border))
        .scroll_xy();
    let mut lines = col().w_full();
    for (i, line) in p.lines.iter().enumerate() {
        lines = lines.child(
            row()
                .child(
                    text((i + 1).to_string())
                        .w(number_width)
                        .font(bound::mono())
                        .color(c(Colour::TextMuted))
                        .a11y_hidden(),
                )
                .child(
                    text(line.clone())
                        .font(bound::mono())
                        .color(c(Colour::Text))
                        .nowrap()
                        .pr(space::S4),
                ),
        );
    }
    code = code.child(lines);
    let note = |key: &'static str, words: String| {
        text(words)
            .key(key)
            .font(caption())
            .color(c(Colour::TextMuted))
            .wrap()
            .w_full()
    };
    let mut out = vec![
        text(size_text(file.bytes))
            .key(keys::SIZE)
            .font(bound::mono())
            .color(c(Colour::TextMuted)),
        code,
    ];
    if p.total > p.lines.len() || p.shortened {
        let mut words = if p.total > p.lines.len() {
            format!("Showing the first {} of {} lines.", p.lines.len(), p.total)
        } else {
            "Showing every line.".to_owned()
        };
        if p.shortened {
            words.push_str(" Long lines are cut.");
        }
        words.push_str(" Copy and Save take all of it.");
        out.push(note(keys::CUT, words));
    }
    out.push(note(
        keys::NOTE,
        format!(
            "The HTML uses the Inter font file inter.woff2 beside it{}. Text sizes are measured with the font the canvas draws, so they are the sizes the canvas lays text out with. The exported page is laid out by the browser that opens it: a text with a tab, a link or CJK characters can break differently there (Warnings names the ones it detects), and any text can if the Inter file is missing.",
            if tailwind {
                format!(", and links {}, the input of the Tailwind v4 compiler", d.css_file)
            } else {
                String::new()
            }
        ),
    ));
    out
}
