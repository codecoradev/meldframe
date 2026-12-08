//! The Text section of a text node: the font size, the weight and the alignment.
//!
//! The weight is a menu of the nine the model takes, in the place of the web's native select. The app layer says whether the node has them
//! (`sections.font_size`, `font_weight`, `text_align`).

use crate::ctx::{Ctx, Opts};
use crate::section::section;
use crate::segmented::segmented;
use crate::words::{TEXT_ALIGNS, WEIGHTS, round2};
use meldframe_app_model::{Property, TextField};
use meldframe_ui_rune::bound::{Colour as C, space};
use meldframe_ui_rune::controls::{Button, Menu, MenuItem};
use rune::{El, col};

pub(crate) fn text_section<S: 'static>(ctx: &Ctx<S>) -> El {
    let p = ctx.p;
    let mut body = vec![ctx.typed(
        "fontSize",
        "Font size",
        round2(p.font_size),
        TextField::FontSize {},
        Opts::default(),
    )];
    if let (Some(weight), Some(align)) = (p.font_weight, p.text_align) {
        body.push(weight_menu(ctx, weight));
        let at = TEXT_ALIGNS.iter().position(|(a, ..)| *a == align);
        let options = TEXT_ALIGNS.map(|(_, shown, name)| (shown, name));
        body.push(
            col()
                .key("text-align")
                .w_full()
                .gap(space::S2)
                .child(
                    ctx.label("Text alignment", C::TextMuted)
                        .key("textAlign-caption"),
                )
                .child(segmented(
                    ctx,
                    "textAlign",
                    "Text alignment",
                    &options,
                    at,
                    ctx.choose(at, |i| Property::TextAlign(TEXT_ALIGNS[i].0)),
                )),
        );
    }
    section(ctx, "section-text", "Text", body)
}

/// The key of the weight menu: a shell that must know whether a menu is open asks where the focus is for its surface
/// (`meldframe_ui_rune::controls::Menu::surface_key`).
pub const WEIGHT_MENU: &str = "weight-menu";

/// The weight as a button that opens a menu of the nine weights: whether it is open is the panel's (`PanelUi`), a row sends the weight
/// (and nothing for the one the node has) and closes it, and Escape or a press outside closes it.
fn weight_menu<S: 'static>(ctx: &Ctx<S>, now: u16) -> El {
    let shown = WEIGHTS
        .iter()
        .find(|(w, ..)| *w == now)
        .map_or_else(|| now.to_string(), |(_, _, name)| (*name).to_owned());
    let trigger = Button::new("prop-fontWeight", shown.clone())
        .on_press(ctx.ui_edit(|ui| ui.toggle_weight()))
        .build(ctx.kit)
        .label(format!("Font weight, {shown}"));
    let mut menu = Menu::new(WEIGHT_MENU, "Font weight", trigger)
        .open(ctx.weight_open())
        .on_close(ctx.ui_edit(|ui| ui.close_weight()));
    for &(w, key, name) in &WEIGHTS {
        let (close, send) = (
            ctx.ui_edit(|ui| ui.close_weight()),
            ctx.act(move || Property::FontWeight(w)),
        );
        menu = menu.item(MenuItem::new(key, name).on_select(move |s: &mut S| {
            close(s);
            if w != now {
                send(s);
            }
        }));
    }
    let mut layer = Vec::new();
    let built = menu.build(ctx.kit, &mut layer);
    ctx.overlays(layer);
    col()
        .key("weight")
        .w_full()
        .gap(space::S2)
        .child(
            ctx.label("Font weight", C::TextMuted)
                .key("fontWeight-caption"),
        )
        .child(built)
}
