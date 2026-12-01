//! The boxes a flat shape cannot draw: a gradient, shadows and a clip are elements, one or two for each such box, placed at the
//! world rectangle of the box. What each element is made of is Rune's own painting (`El::linear_gradient`,
//! `El::radial_gradient`, `El::box_shadow`, `El::clip_rounded`); the rules this module applies are the model's, not Rune's: which
//! box needs one, the CSS geometry of the angle and the order of the layers (shadows behind, then fill, then gradient).
//!
//! The border of such a box is not here: it is a stroke of the flat shape (`paint::border`), so it is never clipped by the
//! box's own clip and lies over its children, as the contract says of the canvas (`docs/fidelity-contract.md`, row `border`).

use crate::overlay::at;
use crate::paint::colour;
use meldframe_camera::Rect;
use meldframe_protocol::GradientKind;
use meldframe_render::{PaintedBox, PaintedGradient, parse_fill};
use rune::{El, Shadow};

/// The most stops Rune takes in a gradient; it is its own limit (`MAX_GRADIENT_STOPS`), and a gradient with more is not drawn
/// by it, so the stops past this many are left out.
const MAX_STOPS: usize = 16;

/// What a box needs beyond the flat shape.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Needs {
    /// A gradient is drawn over the fill.
    pub gradient: bool,
    /// The box has shadows behind it.
    pub shadows: bool,
    /// The box clips what is drawn in it: its own `clip` is on and something in it sticks out.
    pub clip: bool,
}

impl Needs {
    /// Whether the box is more than a fill and a border.
    pub fn any(&self) -> bool {
        self.gradient || self.shadows || self.clip
    }

    /// Whether the box has an element for its body: the layers that are drawn inside its rectangle.
    pub fn body(&self) -> bool {
        self.gradient || self.clip
    }
}

/// What `b` needs. `cuts` says that something drawn inside a clipping box sticks out of it,
/// so the clip changes the picture (`clip` is on by default for a frame, and most clipping frames cut nothing).
pub(crate) fn needs(b: &PaintedBox, cuts: bool) -> Needs {
    Needs {
        gradient: b.gradient.as_ref().is_some_and(|g| !g.stops.is_empty()),
        shadows: b.shadows.iter().any(|s| s.alpha > 0.0),
        clip: b.clip && cuts,
    }
}

/// The element of the shadows of a box: its own rectangle, its radius and the shadows in the model's order (the first is the
/// bottom). Not part of the body, so the box's own clip never cuts it (the export's `box-shadow` is outside `overflow` too).
pub(crate) fn shadows(b: &PaintedBox, at_rect: &Rect, opacity: f64) -> El {
    let mut e = at(format!("shadow-{}", b.id), at_rect).radius(radius(b));
    for s in b.shadows.iter().filter(|s| s.alpha > 0.0) {
        e = e.box_shadow(Shadow {
            x: s.x as f32,
            y: s.y as f32,
            blur: s.blur.max(0.0) as f32,
            spread: s.spread as f32,
            color: colour(s.color, (opacity * s.alpha) as f32),
            inset: false,
        });
    }
    e
}

/// The element of the body of a box: the fill and the gradient over it, cut to the box's rounded corners when it clips, with
/// `inside` (the boxes of a clipping box) drawn in it.
pub(crate) fn body(b: &PaintedBox, at_rect: &Rect, opacity: f64, inside: Vec<El>) -> El {
    let r = radius(b);
    let mut e = at(format!("box-{}", b.id), at_rect).radius(r);
    if let Some((rgb, alpha)) = b.painted_fill() {
        e = e.fill(colour(rgb, (opacity * alpha) as f32));
    }
    if let Some(g) = &b.gradient {
        e = gradient(e, g, (b.w, b.h), opacity);
    }
    if b.clip {
        e = e.clip_rounded(r);
    }
    e.children(inside)
}

/// The corner radius as the flat painter takes it: not below 0, and at most half the shorter side.
fn radius(b: &PaintedBox) -> f32 {
    b.radius.clamp(0.0, (b.w.min(b.h) / 2.0).max(0.0)) as f32
}

/// The gradient of a box over its fill: Rune's linear one at the model's angle (degrees, as CSS: 0 up, 90 right, so Rune's
/// radians of the same convention), or its radial one from the centre to the farthest corner (`web-paint/gradient.ts`,
/// `radialRadius`). Each stop's alpha is multiplied by the box's opacity.
fn gradient(e: El, g: &PaintedGradient, (w, h): (f64, f64), opacity: f64) -> El {
    let mut stops: Vec<(f32, rune::Color)> = g
        .stops
        .iter()
        .take(MAX_STOPS)
        .filter_map(|(pos, hex)| {
            let (rgb, alpha) = parse_fill(hex)?;
            Some((
                pos.clamp(0.0, 1.0) as f32,
                colour(rgb, (opacity * f64::from(alpha) / 255.0) as f32),
            ))
        })
        .collect();
    // One stop is a flat colour over the fill; Rune wants two.
    if stops.len() == 1 {
        stops.push(stops[0]);
    }
    if stops.len() < 2 {
        return e;
    }
    match g.kind {
        GradientKind::Linear => e.linear_gradient(g.angle.to_radians() as f32, stops),
        GradientKind::Radial => {
            let reach = (w / 2.0).hypot(h / 2.0) as f32;
            e.radial_gradient([0.5, 0.5], reach, stops)
        }
    }
}
