//! The boxes a flat shape cannot draw: a gradient, an image, shadows and a clip are elements, one or two for each such box,
//! placed at the world rectangle of the box. What each element is made of is Rune's own painting (`El::linear_gradient`,
//! `El::radial_gradient`, `El::box_shadow`, `El::pixels_fit`, `El::clip_rounded`); the rules this module applies are the model's,
//! not Rune's: which box needs one, the CSS geometry of the angle, the order of the layers (fill, gradient, image) and what an
//! image that is not ready is.
//!
//! The border of such a box is not here: it is a stroke of the flat shape (`paint::border`), so it is never clipped by the
//! box's own clip and lies over its children, as the contract says of the canvas (`docs/fidelity-contract.md`, row `border`).

use crate::overlay::at;
use crate::paint::colour;
use canvas_images_rune::{AssetState, Assets};
use meldframe_camera::Rect;
use meldframe_protocol::{GradientKind, ImageFit, TextAlign};
use meldframe_render::{Paint, PaintedBox, PaintedGradient, parse_fill};
use meldframe_text_rune::{drawn_text, pinned_style};
use rune::{Align, El, Pixels, Shadow, SurfaceFit, el, text};

/// The most stops Rune takes in a gradient; it is its own limit (`MAX_GRADIENT_STOPS`), and a gradient with more is not drawn
/// by it, so the stops past this many are left out.
const MAX_STOPS: usize = 16;

/// What a box needs beyond the flat shape.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Needs {
    /// A gradient is drawn over the fill.
    pub gradient: bool,
    /// The decoded image is drawn over the fill and the gradient: only a ready asset counts.
    pub image: bool,
    /// The box is a text with something to show: its words are an element, and its fill is the ink and not a block.
    pub text: bool,
    /// The box has shadows behind it.
    pub shadows: bool,
    /// The box clips what is drawn in it: its own `clip` is on and something in it sticks out.
    pub clip: bool,
}

impl Needs {
    /// Whether the box is more than a fill and a border.
    pub fn any(&self) -> bool {
        self.gradient || self.image || self.shadows || self.clip || self.text
    }

    /// Whether the box has an element for its body: the layers that are drawn inside its rectangle.
    pub fn body(&self) -> bool {
        self.gradient || self.image || self.clip
    }
}

/// What `b` needs, given the state of its image asset. `cuts` says that something drawn inside a clipping box sticks out of it,
/// so the clip changes the picture (`clip` is on by default for a frame, and most clipping frames cut nothing).
/// A text smaller than `min_font` (`lod::min_font`) is not an element: nothing legible would be drawn.
pub(crate) fn needs(b: &PaintedBox, cuts: bool, assets: &dyn Assets, min_font: f64) -> Needs {
    Needs {
        gradient: b.gradient.as_ref().is_some_and(|g| !g.stops.is_empty()),
        image: b
            .image
            .as_ref()
            .is_some_and(|i| matches!(assets.state(&i.asset_id), AssetState::Ready(_))),
        text: shows_text(b) && b.font_size >= min_font,
        shadows: b.shadows.iter().any(|s| s.alpha > 0.0),
        clip: b.clip && cuts,
    }
}

/// Whether the box is a text with a visible word in it: the one test of the painter (`paint::fill` leaves the fill of such a box out)
/// and of the tree (the box becomes a text element). A size that is not a positive number has no text, as the measurer says (it sizes
/// such a text 0 by 0); a size under a pixel is drawn at that size, as it is measured.
pub(crate) fn shows_text(b: &PaintedBox) -> bool {
    b.paint == Paint::Text && sized(b.font_size) && !drawn_text(&b.text).trim().is_empty()
}

/// Whether a font size is a positive number: any other has no text to draw.
pub(crate) fn sized(points: f64) -> bool {
    points.is_finite() && points > 0.0
}

/// The element of a text box: its words (`meldframe_text_rune::drawn_text`) at the box's rectangle, in the size and weight of the node
/// and the line height the layout measured with (`pinned_style`, so the lines are as tall as the box was sized for), wrapped at the
/// width of the box when it has one (as the web canvas wraps) and aligned by the node's `textAlign`. The ink is the node's fill with
/// the opacity multiplied in; a text with no fill is black, as the web canvas draws it. The model has one family (Inter, the
/// bundled face) and no letter spacing or line height, so there is nothing else to carry. The element draws from the top of its box
/// and is not cut by it: a text taller or wider than its box shows, as on the web canvas, unless a frame above it clips.
pub(crate) fn text_box(b: &PaintedBox, at_rect: &Rect, opacity: f64) -> El {
    let (rgb, alpha) = b.painted_fill().unwrap_or((0, b.fill_alpha));
    let e = text(drawn_text(&b.text).into_owned())
        .font(pinned_style(b.font_size, b.font_weight))
        .color(colour(rgb, (opacity * alpha) as f32))
        .align(match b.text_align {
            TextAlign::Left => Align::Start,
            TextAlign::Center => Align::Center,
            TextAlign::Right => Align::End,
        });
    let e = if at_rect.w > 0.0 {
        e.wrap()
    } else {
        e.nowrap()
    };
    e.key(format!("text-{}", b.id))
        .pin(Some(at_rect.x as f32), Some(at_rect.y as f32), None, None)
        .size(at_rect.w as f32, at_rect.h as f32)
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

/// The element of the body of a box: the fill, the gradient over it and the image over both, cut to the box's rounded corners
/// when it has an image or clips, with `inside` (the boxes of a clipping box) drawn in it.
pub(crate) fn body(
    b: &PaintedBox,
    at_rect: &Rect,
    opacity: f64,
    assets: &dyn Assets,
    inside: Vec<El>,
) -> El {
    let r = radius(b);
    let mut e = at(format!("box-{}", b.id), at_rect).radius(r);
    if let Some((rgb, alpha)) = b.painted_fill() {
        e = e.fill(colour(rgb, (opacity * alpha) as f32));
    }
    if let Some(g) = &b.gradient {
        e = gradient(e, g, (b.w, b.h), opacity);
    }
    let image = b
        .image
        .as_ref()
        .and_then(|i| match assets.state(&i.asset_id) {
            AssetState::Ready(pixels) => Some((i.fit, pixels)),
            _ => None,
        });
    if image.is_some() || b.clip {
        e = e.clip_rounded(r);
    }
    if let Some((fit, pixels)) = image {
        e = e.child(picture(&b.id, fit, &pixels, opacity));
    }
    e.children(inside)
}

/// The corner radius as the flat painter takes it: not below 0, and at most half the shorter side.
fn radius(b: &PaintedBox) -> f32 {
    b.radius.clamp(0.0, (b.w.min(b.h) / 2.0).max(0.0)) as f32
}

/// The image over the whole box: `cover` crops what sticks out, `contain` shows all of it inside the box (the fill shows round
/// it), `fill` stretches it. Rune's `SurfaceFit::Fill` is the covering one and `Fit` the letterboxing one.
fn picture(id: &str, fit: ImageFit, pixels: &Pixels, opacity: f64) -> El {
    let e = el()
        .key(format!("image-{id}"))
        .pin(Some(0.0), Some(0.0), Some(0.0), Some(0.0))
        .opacity(opacity as f32);
    match fit {
        ImageFit::Cover => e.pixels_fit(pixels, SurfaceFit::Fill),
        ImageFit::Contain => e.pixels_fit(pixels, SurfaceFit::Fit),
        ImageFit::Fill => e.pixels(pixels),
    }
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
