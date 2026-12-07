//! The Shadow section: a block for each drop shadow in the order they are drawn (the colour with its swatch and a button that removes
//! it, then the offset, the blur and the spread), and a button that adds one up to the limit the app layer gives.

use crate::ctx::{Ctx, Opts};
use crate::section::{pair, section};
use crate::words::round2;
use meldframe_app_model::{Property, ShadowPart, TextField};
use meldframe_ui_rune::bound::space;
use meldframe_ui_rune::controls::{Button, IconButton, Size};
use rune::{El, col, el, row};

pub(crate) fn shadow<S: 'static>(ctx: &Ctx<S>) -> El {
    let p = ctx.p;
    let mut body = Vec::new();
    for (i, s) in p.shadows.iter().enumerate() {
        let n = i + 1;
        let colour = ctx.colour_field(
            &format!("shadow-{i}-color"),
            &format!("Shadow {n} colour"),
            &s.color,
            TextField::Shadow {
                index: i,
                part: ShadowPart::Color {},
            },
        );
        let remove = IconButton::new("remove", format!("Remove shadow {n}"), ctx.kit.glyph.dash)
            .size(rune_kit::ControlSize::Mini)
            .on_press(ctx.act(move || Property::RemoveShadow(i)))
            .build(ctx.kit)
            .key(format!("prop-shadow-{i}-remove"));
        let numbers = [
            ("x", "X", s.x, ShadowPart::X {}),
            ("y", "Y", s.y, ShadowPart::Y {}),
            ("blur", "Blur", s.blur, ShadowPart::Blur {}),
            ("spread", "Spread", s.spread, ShadowPart::Spread {}),
        ]
        .map(|(key, name, v, part)| {
            ctx.typed(
                &format!("shadow-{i}-{key}"),
                &format!("Shadow {n} {}", name.to_lowercase()),
                round2(v),
                TextField::Shadow { index: i, part },
                Opts::default(),
            )
        });
        body.push(
            col()
                .key(format!("prop-shadow-{i}"))
                .role("group")
                .label(format!("Shadow {n}"))
                .w_full()
                .gap(space::S2)
                .child(
                    row()
                        .key("shadow-colour-row")
                        .w_full()
                        .gap(space::S2)
                        .items_end()
                        // The colour row is as wide as its parent (`w_full`), so it goes in a box that takes what the button leaves;
                        // beside the button directly it would take the whole row and push the button out of the card, which clips it.
                        .child(
                            el().key("shadow-colour-box")
                                .grow(1.0)
                                .min_w(0.0)
                                .child(colour),
                        )
                        .child(remove),
                )
                .child(pair("shadow-numbers", numbers.into())),
        );
    }
    body.push(
        Button::new("prop-shadow-add", "Add shadow")
            .size(Size::Small)
            .disabled(p.shadows.len() >= p.max_shadows)
            .on_press(ctx.act(|| Property::AddShadow {}))
            .build(ctx.kit),
    );
    section(ctx, "section-shadow", "Shadow", body)
}
