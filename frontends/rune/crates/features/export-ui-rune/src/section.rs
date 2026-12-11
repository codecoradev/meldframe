//! The Export section: a heading, the scale, Export as PNG with the plan under it, the button of the HTML dialog and a line of help.

use crate::words::{png_text, scale_id, scale_label};
use crate::{Out, Send, keys};
use meldframe_app_model::{Action, AppLimits, ExportState, PngOp, PngPlan, PngSink};
use meldframe_ui_rune::bound::{self, Colour, Theme, colour, space};
use meldframe_ui_rune::controls::{Button, Segment, Segmented, Size, Variant};
use rune::{El, col, text};
use std::rc::Rc;

/// What the section draws.
#[derive(Debug, Clone, Copy)]
pub struct Props<'a> {
    pub theme: Theme,
    pub export: &'a ExportState,
    pub limits: &'a AppLimits,
    /// Why this platform cannot draw a PNG, in words (`words::NO_PNG_IN_BROWSER`), or none when it can. The buttons are off and the line
    /// under them says it, whatever the plan is: a button that asks for what nothing can carry out would say nothing and make nothing.
    pub png_unavailable: Option<&'a str>,
}

/// The section for the frame the app layer says can be exported, or nothing: there is no section for no selection, for several nodes
/// and for a node that is not a frame (`ExportState::target` is none then).
pub fn section<S: 'static>(props: Props<'_>, send: impl Fn(&mut S, Out) + 'static) -> Option<El> {
    let target = props.export.target.as_ref()?;
    let send: Send<S> = Rc::new(send);
    let k = bound::shared_kit(props.theme);
    let c = |role| colour(props.theme, role);
    let plan = props.export.png.target.as_ref();
    let ready = matches!(plan, Some(PngPlan::Ready { .. })) && props.png_unavailable.is_none();
    let words = match props.png_unavailable {
        Some(why) => why.to_owned(),
        None => plan.map_or(String::new(), |p| {
            png_text(
                p,
                &props.limits.export_scales,
                props.limits.export_max_pixels,
            )
        }),
    };
    let too_large = props.png_unavailable.is_none()
        && matches!(plan, Some(PngPlan::Refused { code, .. }) if code == "too_large");

    let scales = props.limits.export_scales.clone();
    let chosen = scales
        .iter()
        .find(|s| **s == props.export.png.scale)
        .map(|s| scale_id(*s));
    let segments = scales
        .iter()
        .map(|s| Segment::new(scale_id(*s), scale_label(*s)))
        .collect();
    let pick = Rc::clone(&send);
    let scale = Segmented::new(keys::SCALE, "PNG scale", segments, chosen.as_deref())
        .on_select(move |s: &mut S, id: &str| {
            if let Some(scale) = scales.iter().find(|x| scale_id(**x) == id) {
                let op = PngOp::SetScale { scale: *scale };
                pick(s, Out::Action(Action::Png { op }));
            }
        })
        .build(&k);

    let export = Rc::clone(&send);
    let png = export_button(&k, keys::PNG, "Export as PNG", ready, &target.id, export);
    let open = Rc::clone(&send);
    let html = Button::new(keys::HTML, "HTML + Tailwind…")
        .size(Size::Default)
        .on_press(move |s: &mut S| open(s, Out::Action(Action::OpenExport {})))
        .build(&k)
        .w_full();

    Some(
        col()
            .key(keys::SECTION)
            .w_full()
            .gap(space::S2)
            .child(
                text("Export")
                    .key(keys::HEADING)
                    .role("heading")
                    .font(bound::label_strong())
                    .color(c(Colour::TextStrong))
                    .py(space::S2),
            )
            .child(scale)
            .child(png)
            .child(plan_line(props.theme, keys::PLAN, words, too_large))
            .child(html)
            .child(
                text("Exports the selected frame. An agent can export the same way through MCP.")
                    .key(keys::HELP)
                    .font(caption())
                    .color(c(Colour::TextMuted)),
            ),
    )
}

/// The primary button that exports the frame `target` as a PNG at the chosen scale, as wide as its column (the section's). It is
/// disabled unless the plan is ready.
pub(crate) fn export_button<S: 'static>(
    k: &meldframe_ui_rune::controls::Kit,
    key: &'static str,
    label: &str,
    ready: bool,
    id: &str,
    send: Send<S>,
) -> El {
    png_button(k, key, label, ready, id, send).w_full()
}

/// The same at the width of its label, for a row that has another button beside it (the dialog's footer: Close and Export as PNG).
pub(crate) fn png_button<S: 'static>(
    k: &meldframe_ui_rune::controls::Kit,
    key: &'static str,
    label: &str,
    ready: bool,
    id: &str,
    send: Send<S>,
) -> El {
    let id = id.to_owned();
    Button::new(key, label)
        .variant(Variant::Primary)
        .disabled(!ready)
        .on_press(move |s: &mut S| {
            let op = PngOp::Export {
                id: id.clone(),
                to: PngSink::Download,
            };
            send(s, Out::Action(Action::Png { op }));
        })
        .build(k)
}

/// The line under the button: the plan, or why there is none. It is a status region that is always on the page, so a change of
/// the plan is announced, and the refusal for size reads in the danger ink and the plan in the muted one, never by colour alone: the
/// words say which.
pub(crate) fn plan_line(theme: Theme, key: &'static str, words: String, too_large: bool) -> El {
    let ink = if too_large {
        Colour::DangerText
    } else {
        Colour::TextMuted
    };
    let font = if too_large { caption() } else { caption_mono() };
    col()
        .key(key)
        .role("status")
        .w_full()
        // The plan can name a file and a size: a long unbroken one would push past the card's edge (the web copy's
        // `break-all`), so the text breaks anywhere and stays in its box.
        .child(
            text(words)
                .key("text")
                .font(font)
                .color(colour(theme, ink))
                .wrap_anywhere(),
        )
}

/// The caption size at the regular weight, for a note (the kit's `caption` is the bold one of a count).
pub(crate) fn caption() -> rune::TextStyle {
    bound::text_style(bound::font_size::CAPTION, bound::font_weight::REGULAR)
}

/// The same in the mono face, for a file name and a size.
pub(crate) fn caption_mono() -> rune::TextStyle {
    caption().family(bound::font_family(true))
}
