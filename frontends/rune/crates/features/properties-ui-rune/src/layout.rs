//! The Layout section of a frame: free, row or column; for a row or a column the gap, the padding (one value for all sides and
//! each side) and where the children sit across the layout and along it.

use crate::ctx::{Ctx, Opts};
use crate::section::{pair, section};
use crate::segmented::segmented;
use crate::words::{ALIGNS, JUSTIFIES, LAYOUT_MODES, SIDES, round2, side_of};
use meldframe_app_model::{Property, TextField};
use meldframe_protocol::LayoutMode;
use meldframe_ui_rune::bound::{Colour as C, space};
use rune::{El, col};

pub(crate) fn layout<S: 'static>(ctx: &Ctx<S>) -> El {
    let p = ctx.p;
    let at = LAYOUT_MODES
        .iter()
        .position(|(m, _)| *m == p.layout)
        .unwrap_or(0);
    let mut body = vec![segmented(
        ctx,
        "layout",
        "Layout direction",
        &LAYOUT_MODES.map(|(_, name)| (name, name)),
        at,
        ctx.choose(at, |i| Property::Layout(LAYOUT_MODES[i].0)),
    )];
    if p.layout != LayoutMode::None {
        // The four sides can differ, and then there is no one value for all of them: the field is empty and says Mixed.
        let all = Opts {
            placeholder: p.padding_uniform.is_none().then_some("Mixed"),
            ..Opts::default()
        };
        body.push(pair(
            "gap-padding",
            vec![
                ctx.typed(
                    "gap",
                    "Gap",
                    round2(p.gap),
                    TextField::Gap {},
                    Opts::default(),
                ),
                ctx.typed(
                    "padding",
                    "Padding, all sides",
                    p.padding_uniform.map(round2).unwrap_or_default(),
                    TextField::PaddingAll {},
                    all,
                ),
            ],
        ));
        let sides = SIDES
            .iter()
            .map(|&(side, key)| {
                ctx.typed(
                    &format!("padding-{key}"),
                    &format!("Padding {key}"),
                    round2(side_of(&p.padding, side)),
                    TextField::Padding { side },
                    Opts::default(),
                )
            })
            .collect();
        body.push(pair("padding-sides", sides));
        let align = ALIGNS.iter().position(|(a, _)| *a == p.align).unwrap_or(0);
        let justify = JUSTIFIES
            .iter()
            .position(|(j, _)| *j == p.justify)
            .unwrap_or(0);
        body.push(
            col()
                .key("layout-places")
                .w_full()
                .gap(space::S2)
                .child(ctx.label("Align", C::TextMuted).key("align-caption"))
                .child(segmented(
                    ctx,
                    "align",
                    "Align children",
                    &ALIGNS.map(|(_, name)| (name, name)),
                    align,
                    ctx.choose(align, |i| Property::Align(ALIGNS[i].0)),
                ))
                .child(ctx.label("Justify", C::TextMuted).key("justify-caption"))
                .child(segmented(
                    ctx,
                    "justify",
                    "Justify children",
                    &JUSTIFIES.map(|(_, name)| (name, name)),
                    justify,
                    ctx.choose(justify, |i| Property::Justify(JUSTIFIES[i].0)),
                )),
        );
    }
    section(ctx, "section-layout", "Layout", body)
}
