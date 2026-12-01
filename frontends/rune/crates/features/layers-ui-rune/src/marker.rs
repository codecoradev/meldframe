//! What a row shows beside its name that is drawn and not written: the marker of the node's kind, and the dot of an actor. Both
//! are shapes of the token table, decorative (the kind is in the row's description and the actor is named in text).

use meldframe_app_model::ActorTone;
use meldframe_protocol::NodeKind;
use meldframe_ui_rune::bound::{Colour, Theme, caption, colour, radius, space, stroke};
use rune::{El, el, text};

/// The size of the marker of a kind, in points: the third step of the space scale.
const MARKER: f32 = space::S3;

/// The size of the dot of an actor: the second step.
const DOT: f32 = space::S2;

/// The marker of a kind: an outline for a frame, a filled square for a rectangle, a filled circle for an ellipse, a `T` for a
/// text and an outlined circle for a shader. `tone` is the colour the row gives its icons.
pub(crate) fn kind(theme: Theme, kind: NodeKind, tone: Colour) -> El {
    let ink = colour(theme, tone);
    let shape = || el().size(MARKER, MARKER);
    match kind {
        NodeKind::Frame => shape().radius(radius::XS).border(stroke::ICON, ink),
        NodeKind::Rect => shape().radius(radius::XS).fill(ink),
        NodeKind::Ellipse => shape().radius(radius::PILL).fill(ink),
        NodeKind::Shader => shape().radius(radius::PILL).border(stroke::ICON, ink),
        NodeKind::Text => text("T")
            .font(caption())
            .color(ink)
            .w(MARKER)
            .center()
            .a11y_hidden(),
    }
}

/// The colour role of an actor's tone: a person has one, an agent one of three (the app layer picks, nothing is hashed here).
pub(crate) fn tone(tone: ActorTone) -> Colour {
    match tone {
        ActorTone::Person => Colour::Person,
        ActorTone::Agent1 => Colour::Agent1,
        ActorTone::Agent2 => Colour::Agent2,
        ActorTone::Agent3 => Colour::Agent3,
    }
}

/// The dot of an actor in its tone.
pub(crate) fn dot(theme: Theme, actor_tone: ActorTone) -> El {
    el().key("actor-dot")
        .size(DOT, DOT)
        .radius(radius::PILL)
        .fill(colour(theme, tone(actor_tone)))
        .a11y_hidden()
}
