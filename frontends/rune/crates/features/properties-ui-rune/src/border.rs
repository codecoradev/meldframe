//! The Border section: the width, the colour with its swatch, and where the border sits.
//!
//! While there is a border a Remove button sends the width 0 (the one command of the width field: the colour and the position stay, so one undo
//! brings all three back).

use crate::ctx::{Ctx, Opts};
use crate::section::{pair, section};
use crate::segmented::segmented;
use crate::words::{BORDER_POSITIONS, round2};
use meldframe_app_model::{Action, Property, TextField, TypedText};
use meldframe_ui_rune::bound::space;
use meldframe_ui_rune::controls::IconButton;
use rune::{El, Tx, el, row};

pub(crate) fn border<S: 'static>(ctx: &Ctx<S>) -> El {
    let p = ctx.p;
    let width = ctx.typed(
        "border-width",
        "Border width",
        round2(p.border.width),
        TextField::BorderWidth {},
        Opts::default(),
    );
    let colour = ctx.colour_field(
        "border-color",
        "Border colour",
        &p.border.color,
        TextField::BorderColor {},
    );
    let mut body = vec![pair("border-fields", vec![width, colour])];
    if p.border.width > 0.0 {
        let at = BORDER_POSITIONS
            .iter()
            .position(|(b, _)| *b == p.border.position);
        let options = BORDER_POSITIONS.map(|(_, name)| (name, name));
        let (send, id) = (ctx.sender(), p.id.clone());
        let remove = IconButton::new("remove", "Remove border", ctx.kit.glyph.dash)
            .size(rune_kit::ControlSize::Mini)
            .on_press_tx(move |s: &mut S, tx: &mut Tx| {
                // The button goes away with the border, so the focus moves first, to the width field, which stays.
                tx.focus("prop-border-width", false);
                if let Some(send) = &send {
                    send(
                        s,
                        Action::Typed {
                            entry: TypedText::Property {
                                id: id.clone(),
                                field: TextField::BorderWidth {},
                                text: "0".to_owned(),
                            },
                        },
                    );
                }
            })
            .build(ctx.kit)
            .key("prop-border-remove");
        body.push(
            row()
                .key("border-position-row")
                .w_full()
                .gap(space::S2)
                .items_center()
                // The group is as wide as its parent (`w_full`), so it goes in a box that takes what the button leaves; set beside the
                // button directly it would take the whole row and push the button out of the card, which clips it.
                .child(
                    el().key("border-position-box")
                        .grow(1.0)
                        .min_w(0.0)
                        .child(segmented(
                            ctx,
                            "border-position",
                            "Border position",
                            &options,
                            at,
                            ctx.choose(at, |i| Property::BorderPosition(BORDER_POSITIONS[i].0)),
                        )),
                )
                .child(remove),
        );
    }
    section(ctx, "section-border", "Border", body)
}
