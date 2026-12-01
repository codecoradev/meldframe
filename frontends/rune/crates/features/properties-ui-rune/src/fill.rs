//! The Fill section: the type switch (solid, linear, radial, image, none, as far as the app layer says the node can take them), then the
//! fields of the type: a colour (or the chip of the variable it is bound to), or a gradient with its angle, a bar, its stops and a
//! button to add one.

use crate::bind::bind;
use crate::chip::chip;
use crate::ctx::{Ctx, Opts};
use crate::image::{current, picker};
use crate::section::section;
use crate::segmented::segmented;
use crate::swatch::swatch;
use crate::words::{round2, stop_percent};
use meldframe_app_model::{Action, BindField, FillKind, Property, TextField};
use meldframe_ui_rune::bound::{self, Colour as C, HAIRLINE, radius, space};
use meldframe_ui_rune::controls::{Button, IconButton, Size};
use rune::{Color, El, Tx, col, el, row};
use std::f32::consts::FRAC_PI_2;

/// The types the switch offers: the Image type is there where the app layer says the node can hold one (`image_allowed`), before None,
/// and the gradients where it says a gradient can be painted (`gradient_allowed`).
fn types(p: &meldframe_app_model::Properties) -> Vec<(FillKind, &'static str)> {
    let mut all = vec![(FillKind::Solid, "Solid")];
    if p.gradient_allowed {
        all.extend([(FillKind::Linear, "Linear"), (FillKind::Radial, "Radial")]);
    }
    if p.image_allowed {
        all.push((FillKind::Image, "Image"));
    }
    all.push((FillKind::None, "None"));
    all
}

pub(crate) fn fill<S: 'static>(ctx: &Ctx<S>) -> El {
    let p = ctx.p;
    let types = types(p);
    let at = types
        .iter()
        .position(|(k, _)| *k == p.fill_kind)
        .unwrap_or(0);
    let options: Vec<(&str, &str)> = types.iter().map(|&(_, name)| (name, name)).collect();
    let (send, id, now) = (ctx.sender(), p.id.clone(), p.fill_kind);
    let kinds: Vec<FillKind> = types.iter().map(|&(k, _)| k).collect();
    let switch = segmented(
        ctx,
        "fill-type",
        "Fill type",
        &options,
        at,
        move |s: &mut S, i: usize, tx: &mut Tx| {
            let Some(send) = &send else { return };
            match kinds[i] {
                // The image is chosen in the picker: the type switch itself cannot make one. The picker takes the focus to its first tile
                // once there is one.
                FillKind::Image => {
                    send(s, Action::OpenAssets { id: id.clone() });
                    tx.focus_when_shown("image-tile-0", true);
                }
                kind if kind != now => send(
                    s,
                    Action::SetProperty {
                        id: id.clone(),
                        property: Property::FillType(kind),
                    },
                ),
                _ => {}
            }
        },
    );
    let mut body = vec![switch];
    // The picker is open while the app state says it is open for this node.
    if let Some(a) = ctx
        .assets
        .filter(|a| a.target.as_deref() == Some(p.id.as_str()))
    {
        body.push(picker(ctx, a));
    }
    match (p.fill_kind, &p.gradient) {
        (FillKind::Linear | FillKind::Radial, Some(g)) => body.extend(gradient(ctx, g)),
        (FillKind::Image, _) => body.extend(current(ctx)),
        (FillKind::Solid, _) => body.push(solid(ctx)),
        _ => {}
    }
    section(ctx, "section-fill", "Fill", body)
}

/// The colour: the chip of its variable, or a field with a swatch.
fn solid<S: 'static>(ctx: &Ctx<S>) -> El {
    let p = ctx.p;
    match p.bindings.iter().find(|b| b.field == BindField::Fill) {
        Some(b) => chip(ctx, BindField::Fill, "", b, &p.fill, Some(&p.fill)),
        None => row()
            .key("fill-bind-row")
            .w_full()
            .gap(space::S2)
            .items_end()
            .child(
                ctx.colour_field("fill", "Fill", &p.fill, TextField::Fill {})
                    .grow(1.0)
                    .min_w(0.0),
            )
            .child(bind(ctx, BindField::Fill)),
    }
}

/// The angle of a linear gradient, a bar of the gradient, a row for each stop and the button that adds one.
fn gradient<S: 'static>(ctx: &Ctx<S>, g: &meldframe_protocol::Gradient) -> Vec<El> {
    let p = ctx.p;
    let mut out = Vec::new();
    if p.fill_kind == FillKind::Linear {
        out.push(ctx.typed(
            "gradient-angle",
            "Angle",
            round2(g.angle),
            TextField::GradientAngle {},
            Opts::default(),
        ));
    }
    let stops: Vec<(f32, Color)> = g
        .stops
        .iter()
        .filter_map(|s| Some((s.pos as f32, bound::parse(&s.color).ok()?)))
        .collect();
    out.push(
        el().key("prop-gradient-bar")
            .role("img")
            .label(format!("Gradient, {} stops", g.stops.len()))
            .w_full()
            .h(space::S4)
            .radius(radius::XS)
            .border(HAIRLINE, ctx.c(C::Border))
            .linear_gradient(FRAC_PI_2, stops),
    );
    let mut list = col().key("gradient-stops").w_full().gap(space::S2);
    for (i, s) in g.stops.iter().enumerate() {
        let n = i + 1;
        let remove = IconButton::new("remove", format!("Remove stop {n}"), ctx.kit.glyph.dash)
            .size(rune_kit::ControlSize::Mini)
            .disabled(g.stops.len() <= p.min_stops)
            .on_press(ctx.act(move || Property::RemoveGradientStop(i)))
            .build(ctx.kit)
            .key(format!("prop-gradient-{i}-remove"));
        let field = |key: &str, label: String, value: String, f: TextField| {
            ctx.typed(
                &format!("gradient-{i}-{key}"),
                &label,
                value,
                f,
                Opts::default(),
            )
            .grow(1.0)
            .min_w(0.0)
        };
        list = list.child(
            row()
                .key(format!("prop-gradient-stop-{i}"))
                .role("group")
                .label(format!("Stop {n}"))
                .w_full()
                .gap(space::S2)
                .items_end()
                .child(swatch(&s.color, ctx.c(C::Border)).mb(space::S2))
                .child(field(
                    "color",
                    format!("Stop {n} colour"),
                    s.color.clone(),
                    TextField::StopColor { index: i },
                ))
                .child(field(
                    "pos",
                    format!("Stop {n} position"),
                    stop_percent(s.pos),
                    TextField::StopPos { index: i },
                ))
                .child(remove),
        );
    }
    out.push(list);
    out.push(
        Button::new("prop-gradient-add", "Add stop")
            .size(Size::Small)
            .disabled(g.stops.len() >= p.max_stops)
            .on_press(ctx.act(|| Property::AddGradientStop {}))
            .build(ctx.kit),
    );
    out
}
