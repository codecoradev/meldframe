//! The Export dialog: the kit's Dialog over the page with the tabs, the HTML tab and the PNG tab.

use crate::section::{plan_line, png_button};
use crate::state::Tab as TabId;
use crate::ui::ExportUi;
use crate::words::png_text;
use crate::{Out, Send, html, keys};
use meldframe_app_model::{Action, AppLimits, ExportState, PngOp, PngPlan};
use meldframe_ui_rune::bound::{self, Colour, Theme, colour, space};
use meldframe_ui_rune::controls::{Button, Dialog, Kit, Segment, Segmented, Tab, Tabs};
use rune::{El, ScrollSpec, col, row, text};

/// The most the contents of the dialog are high before they scroll, in points. With the tabs, the footer and the header the dialog is
/// 706 high with the review note shown and 627 without it (measured in the headless runtime, `tests/dialog_window.rs`), which fits
/// the editor's smallest window (1280 by 800). In a shorter window the kit's Dialog caps the panel at the window less 16 points of
/// margin on each side and the body gives way (it and the column that holds it may shrink), and the footer stays on screen, inside the
/// panel on both axes, on both tabs, down to a window of about 340 points, where the body is nothing left to give; under that the
/// footer is clipped. What the body gives up is the HTML tab's preview, which is below the Style row and the file switch and is
/// reached by scrolling the body (`tests/dialog_window.rs` scrolls it with the wheel): measured here, in points,
///
/// | window high | body high | preview in view before a scroll (of 288) | most in view after scrolling |
/// |---|---|---|---|
/// | 900 | 400 | 275 | 288 |
/// | 650 | 312 | 187 | 288 |
/// | 450 | 112 | 0 (only the Style row) | 112 |
/// | 340 | 2 | 0 | 2 |
///
/// So under about 700 points the preview needs a scroll, at 450 only 112 points of it (a few lines) are in view at a time, and at 340
/// it cannot be read. The tests pin the rows of 650, 450 and 340 (the 900 row was measured, not pinned). The keyboard path to the
/// preview (the region takes focus) was not tried.
const BODY_HEIGHT: f32 = 400.0;
use std::rc::Rc;

/// What the dialog draws.
#[derive(Debug, Clone, Copy)]
pub struct DialogProps<'a> {
    pub theme: Theme,
    pub export: &'a ExportState,
    pub limits: &'a AppLimits,
    /// `AppState::activity.unreviewed_count`: none while the list of batches has not loaded.
    pub unreviewed: Option<u32>,
    pub ui: &'a ExportUi,
    /// As [`crate::Props::png_unavailable`]: the PNG tab says why there is no PNG here and its button is off.
    pub png_unavailable: Option<&'a str>,
}

/// The dialog, put in `layer` while the app layer holds one (`ExportState::dialog`); there is nothing of it in the page otherwise. The
/// focus rules are the kit's (`meldframe-ui-rune` `tests/focus.rs`); on opening, the focus is on the selected tab.
pub fn dialog<S: 'static>(
    props: DialogProps<'_>,
    send: impl Fn(&mut S, Out) + 'static,
    layer: &mut Vec<El>,
) {
    let Some(d) = props.export.dialog.as_ref() else {
        return;
    };
    let send: Send<S> = Rc::new(send);
    let k = bound::shared_kit(props.theme);
    let view = props.ui.view_for(&d.frame);
    let pick = Rc::clone(&send);
    let tabs = Tabs::new(
        keys::TABS,
        "Export format",
        vec![Tab::new("html", "HTML + Tailwind"), Tab::new("png", "PNG")],
        if view.tab == TabId::Png {
            "png"
        } else {
            "html"
        },
    )
    .autofocus_selected(true)
    .on_select(move |s: &mut S, id: &str| {
        pick(
            s,
            Out::Tab(if id == "png" { TabId::Png } else { TabId::Html }),
        );
    })
    .build(&k);
    let (content, footer) = if view.tab == TabId::Png {
        png_tab(props, &k, &send)
    } else {
        html::html_tab(props.theme, &k, d, &view, props.unreviewed, &send)
    };
    // The contents scroll when they are taller than the dialog is meant to be; the tabs and the footer (the review note, the line the
    // last copy or save said, and the buttons) stay where they are.
    let region = col()
        .key(keys::BODY)
        .w_full()
        .max_h(BODY_HEIGHT)
        .shrink()
        .min_h(0.0)
        .scroll(ScrollSpec::default())
        .child(content);
    let close = Rc::clone(&send);
    Dialog::new(keys::DIALOG, format!("Export {}", d.name))
        .description(format!(
            "Export the frame {} as HTML or as a PNG image. Your file is not changed.",
            d.name
        ))
        .child(
            col()
                .gap(space::S3)
                .padding(space::S4)
                .shrink()
                .min_h(0.0)
                .child(tabs)
                .child(region)
                .child(footer),
        )
        .open(true)
        .on_close(move |s: &mut S| close(s, Out::Action(Action::CloseExport {})))
        .build(&k, layer);
}

/// The PNG tab: the scale, the plan of the dialog's own frame (not whatever is selected now), Close and Export as PNG.
fn png_tab<S: 'static>(props: DialogProps<'_>, k: &Kit, send: &Send<S>) -> (El, El) {
    let c = |role| colour(props.theme, role);
    let Some(d) = props.export.dialog.as_ref() else {
        return (col(), col());
    };
    let plan = props.export.png.dialog.as_ref();
    let ready = matches!(plan, Some(PngPlan::Ready { .. })) && props.png_unavailable.is_none();
    let too_large = props.png_unavailable.is_none()
        && matches!(plan, Some(PngPlan::Refused { code, .. }) if code == "too_large");
    let words = match props.png_unavailable {
        Some(why) => why.to_owned(),
        None => plan.map_or_else(
            || crate::words::NOTHING.to_owned(),
            |p| {
                png_text(
                    p,
                    &props.limits.export_scales,
                    props.limits.export_max_pixels,
                )
            },
        ),
    };
    let scales = props.limits.export_scales.clone();
    let chosen = scales
        .iter()
        .find(|s| **s == props.export.png.scale)
        .map(|s| crate::words::scale_id(*s));
    let to = Rc::clone(send);
    let scale = Segmented::new(
        keys::DIALOG_SCALE,
        "Scale",
        scales
            .iter()
            .map(|s| Segment::new(crate::words::scale_id(*s), crate::words::scale_label(*s)))
            .collect(),
        chosen.as_deref(),
    )
    .on_select(move |s: &mut S, id: &str| {
        if let Some(scale) = scales.iter().find(|x| crate::words::scale_id(**x) == id) {
            let op = PngOp::SetScale { scale: *scale };
            to(s, Out::Action(Action::Png { op }));
        }
    })
    .build(k);
    let close = Rc::clone(send);
    let png = png_button(
        k,
        keys::DIALOG_PNG,
        "Export as PNG",
        ready,
        &d.frame,
        Rc::clone(send),
    );
    let body = col()
        .key(keys::PNG_TAB)
        .w_full()
        .gap(space::S3)
        .child(
            text("Scale")
                .font(bound::label_strong())
                .color(c(Colour::TextStrong)),
        )
        .child(scale)
        .child(plan_line(props.theme, keys::DIALOG_PLAN, words, too_large));
    let footer = col().key(keys::FOOTER).w_full().child(
        row()
            .w_full()
            .gap(space::S2)
            .justify_end()
            .child(
                Button::new(keys::CLOSE, "Close")
                    .on_press(move |s: &mut S| close(s, Out::Action(Action::CloseExport {})))
                    .build(k),
            )
            .child(png),
    );
    (body, footer)
}
