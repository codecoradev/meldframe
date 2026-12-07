//! The paint half of a box's declarations: fill, gradient, image, radius, shadows (`paint`) and the border as
//! `::after` (`after`), read from the painted box of the render step (contract, sections 4.2 and 4.3).

use crate::decl::{Cx, Style, colour, d, length, safe_colour};
use crate::names::{css_escape, num, px};
use crate::report::Report;
use meldframe_layout::Rect;
use meldframe_protocol::{Bind, BorderPosition, ImageFit, Node, NodeKind, is_asset_id};
use meldframe_render::{PaintedBox, PaintedGradient};

fn gradient_css(g: &PaintedGradient) -> String {
    let stops: Vec<String> = g
        .stops
        .iter()
        .map(|(pos, c)| format!("{c} {}%", num((pos * 100.0 * 1e4).round() / 1e4)))
        .collect();
    match g.kind {
        meldframe_protocol::GradientKind::Linear => {
            format!("linear-gradient({}deg,{})", num(g.angle), stops.join(","))
        }
        meldframe_protocol::GradientKind::Radial => {
            format!(
                "radial-gradient(circle farthest-corner,{})",
                stops.join(",")
            )
        }
    }
}

/// Fill, gradient, image, radius, shadows and opacity of a box that is not text.
pub(crate) fn paint(cx: &Cx, n: &Node, b: &PaintedBox, s: &mut Style, rep: &mut Report) {
    let id = &n.id;
    let fill = colour(cx, &n.fill, b.painted_fill(), id, rep);
    let mut layers: Vec<(String, &str)> = Vec::new();
    let mut image = b.image.as_ref();
    if let Some(img) = image
        && !is_asset_id(&img.asset_id)
    {
        rep.unsupported(
            "invalid_asset",
            id,
            "the image is not an asset id (64 hex digits); it was left out",
        );
        image = None;
    }
    if let Some(img) = image {
        rep.asset(&img.asset_id);
        let size = match img.fit {
            ImageFit::Cover => "cover",
            ImageFit::Contain => "contain",
            ImageFit::Fill => "100% 100%",
        };
        let base = css_escape(cx.asset_base, "-_./:");
        layers.push((format!("url({base}{})", img.asset_id), size));
    }
    if let Some(g) = &b.gradient {
        layers.push((gradient_css(g), "100% 100%"));
    }
    if n.kind == NodeKind::Shader {
        let c1 = fill.clone().unwrap_or_else(|| "transparent".into());
        let c2 = safe_colour(&n.fill2, "fill2", id, rep);
        layers.push((format!("linear-gradient(135deg,{c1},{c2})"), "100% 100%"));
        rep.unsupported("shader_approximated", id, "a shader has no CSS form: it is exported as a gradient from fill to fill2, whatever its preset");
    } else if let Some(c) = fill {
        s.main.push(d("background-color", c));
    }
    if !layers.is_empty() {
        let urls: Vec<&str> = layers.iter().map(|l| l.0.as_str()).collect();
        s.main.push(d("background-image", urls.join(",")));
        if image.is_some() {
            let size: Vec<&str> = layers.iter().map(|l| l.1).collect();
            s.main.extend([
                d("background-size", size.join(",")),
                d("background-position", "center"),
                d("background-repeat", "no-repeat"),
            ]);
        }
    }
    if n.kind == NodeKind::Ellipse {
        s.main.push(d("border-radius", "50%"));
    } else if b.radius > 0.0 || matches!(n.radius, Bind::Var(_)) {
        let v = length(cx, &n.radius, b.radius, "radius", id, rep);
        if v != "0px" {
            s.main.push(d("border-radius", v));
        }
    }
    if !n.shadows.is_empty() {
        // The model draws the first shadow at the bottom; CSS draws the first at the top.
        let list: Vec<String> = n
            .shadows
            .iter()
            .rev()
            .map(|w| {
                format!(
                    "{} {} {} {} {}",
                    px(w.x),
                    px(w.y),
                    px(w.blur),
                    px(w.spread),
                    safe_colour(&w.color, "shadows.color", id, rep)
                )
            })
            .collect();
        s.main.push(d("box-shadow", list.join(",")));
    }
}

/// The border: paint only, as `::after` on the box, so that it takes no room (contract, section 4.2).
pub(crate) fn after(
    cx: &Cx,
    n: &Node,
    b: &PaintedBox,
    rect: Rect,
    s: &mut Style,
    rep: &mut Report,
) {
    let w = n.border.width;
    let (inset, grow) = match n.border.position {
        BorderPosition::Inside => (0.0, 0.0),
        BorderPosition::Center => (-w / 2.0, w / 2.0),
        BorderPosition::Outside => (-w, w),
    };
    let radius = if n.kind == NodeKind::Ellipse {
        Some("50%".to_owned())
    } else if let Some(name) = n.radius.var_id().and_then(|v| cx.names.get(v)) {
        let (hw, hh) = (px(rect.w / 2.0), px(rect.h / 2.0));
        Some(format!(
            "calc(min(var({name}) * 1px, {hw}, {hh}) + {})",
            px(grow)
        ))
    } else if b.radius > 0.0 {
        Some(px(b.radius.min(rect.w / 2.0).min(rect.h / 2.0) + grow))
    } else {
        None
    };
    s.after.extend([
        d("content", "\"\""),
        d("position", "absolute"),
        d("pointer-events", "none"),
        d("inset", px(inset)),
    ]);
    let colour = safe_colour(&n.border.color, "border.color", &n.id, rep);
    s.after
        .push(d("border", format!("{} solid {colour}", px(w))));
    if let Some(r) = radius {
        s.after.push(d("border-radius", r));
    }
}
