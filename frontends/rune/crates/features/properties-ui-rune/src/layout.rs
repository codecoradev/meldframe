//! The Layout section of a frame: free, row, column or grid; for a row or a column the gap, the padding (one value for all sides and
//! each side) and where the children sit across the layout and along it; for a grid the two lists of tracks (`grid.rs`), the same
//! gap and padding, and where a child sits in its cell, horizontally and vertically.

use crate::ctx::{Ctx, Opts};
use crate::grid::tracks;
use crate::section::{pair, section};
use crate::segmented::segmented;
use crate::words::{ALIGNS, GRID_JUSTIFIES, JUSTIFIES, LAYOUT_MODES, SIDES, round2, side_of};
use meldframe_app_model::{Axis, Property, TextField};
use meldframe_protocol::{Justify, LayoutMode};
use meldframe_ui_rune::bound::{Colour as C, space};
use rune::{El, col};

pub(crate) fn layout<S: 'static>(ctx: &Ctx<S>) -> El {
    let p = ctx.p;
    let at = LAYOUT_MODES.iter().position(|(m, _)| *m == p.layout);
    let mut body = vec![segmented(
        ctx,
        "layout",
        "Layout direction",
        &LAYOUT_MODES.map(|(_, name)| (name, name)),
        at,
        ctx.choose(at, |i| Property::Layout(LAYOUT_MODES[i].0)),
    )];
    let grid = p.layout == LayoutMode::Grid;
    if grid {
        body.push(tracks(ctx, Axis::Width));
        body.push(tracks(ctx, Axis::Height));
    }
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
        // In a grid the two settings place a child in its cell, so they are named by their direction and not as across and along.
        let justifies: &[(Justify, &str)] = if grid { &GRID_JUSTIFIES } else { &JUSTIFIES };
        let (align_words, justify_words) = if grid {
            ("Align, vertical", "Justify, horizontal")
        } else {
            ("Align", "Justify")
        };
        let align = ALIGNS.iter().position(|(a, _)| *a == p.align);
        let justify = justifies.iter().position(|(j, _)| *j == p.justify);
        let justify_options: Vec<(&str, &str)> = justifies.iter().map(|(_, n)| (*n, *n)).collect();
        body.push(
            col()
                .key("layout-places")
                .w_full()
                .gap(space::S2)
                .child(ctx.label(align_words, C::TextMuted).key("align-caption"))
                .child(segmented(
                    ctx,
                    "align",
                    if grid {
                        "Align children, vertical"
                    } else {
                        "Align children"
                    },
                    &ALIGNS.map(|(_, name)| (name, name)),
                    align,
                    ctx.choose(align, |i| Property::Align(ALIGNS[i].0)),
                ))
                .child(
                    ctx.label(justify_words, C::TextMuted)
                        .key("justify-caption"),
                )
                .child(segmented(
                    ctx,
                    "justify",
                    if grid {
                        "Justify children, horizontal"
                    } else {
                        "Justify children"
                    },
                    &justify_options,
                    justify,
                    ctx.choose(justify, {
                        let justifies = justifies.to_vec();
                        move |i| Property::Justify(justifies[i].0)
                    }),
                )),
        );
    }
    section(ctx, "section-layout", "Layout", body)
}
