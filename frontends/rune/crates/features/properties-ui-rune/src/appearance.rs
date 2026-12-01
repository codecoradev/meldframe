//! The Appearance section: the opacity and the corner radius (the chip of the variable when the field is bound), and whether a
//! frame clips what is drawn outside it.

use crate::bind::bind;
use crate::chip::chip;
use crate::ctx::{Ctx, Opts};
use crate::section::{pair, section};
use crate::words::{percent, round2};
use meldframe_app::variables::variables_panel::field_name;
use meldframe_app_model::{BindField, Property, TextField};
use meldframe_ui_rune::bound::space;
use rune::{El, col, row};

pub(crate) fn appearance<S: 'static>(ctx: &Ctx<S>) -> El {
    let p = ctx.p;
    let bound = |f| p.bindings.iter().find(|b| b.field == f);
    let opacity = match bound(BindField::Opacity) {
        Some(b) => chip(
            ctx,
            BindField::Opacity,
            "Opacity",
            b,
            &format!("{} %", percent(p.opacity)),
            None,
        ),
        None => with_bind(
            ctx,
            BindField::Opacity,
            ctx.typed(
                "opacity",
                "Opacity",
                percent(p.opacity),
                TextField::Opacity {},
                Opts::default(),
            ),
        ),
    };
    let radius = p.sections.radius.then(|| match bound(BindField::Radius) {
        Some(b) => chip(
            ctx,
            BindField::Radius,
            "Corner radius",
            b,
            &round2(p.radius),
            None,
        ),
        None => with_bind(
            ctx,
            BindField::Radius,
            ctx.typed(
                "radius",
                "Corner radius",
                round2(p.radius),
                TextField::Radius {},
                Opts::default(),
            ),
        ),
    });
    // A chip is as wide as the section; two fields share a row.
    let chips = bound(BindField::Opacity).is_some()
        || (radius.is_some() && bound(BindField::Radius).is_some());
    let mut body = Vec::new();
    match radius {
        Some(r) if chips => body.push(
            col()
                .key("appearance-fields")
                .w_full()
                .gap(space::S3)
                .child(opacity)
                .child(r),
        ),
        Some(r) => body.push(pair("appearance-fields", vec![opacity, r])),
        None => body.push(opacity),
    }
    if p.sections.clip {
        body.push(ctx.switch("prop-clip", "Clip content", p.clip, Property::Clip));
    }
    section(ctx, "section-appearance", "Appearance", body)
}

/// A field with the bind button of its variable at its end.
fn with_bind<S: 'static>(ctx: &Ctx<S>, field: BindField, input: El) -> El {
    row()
        .key(format!("bind-row-{}", field_name(field)))
        .w_full()
        .gap(space::S2)
        .items_end()
        .child(input.grow(1.0).min_w(0.0))
        .child(bind(ctx, field))
}
