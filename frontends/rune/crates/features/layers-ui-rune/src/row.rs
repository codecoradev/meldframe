//! One row of the Layers panel: the disclosure of a node that has children, then a button that selects the node and holds the
//! marker of its kind, its name, and who changed it last. The row is a list item that carries the fill (selected, hovered) and the
//! indent; the two buttons are its controls, in the order a person meets them, as in the web copy.

use crate::follow::row_key;
use crate::marker;
use meldframe_app::Action;
use meldframe_app_model::LayerRow;
use meldframe_protocol::NodeKind;
use meldframe_ui_rune::bound::{
    Colour, Effect, Theme, caption, colour, effect, label, label_strong, radius, size, space,
    stroke,
};
use rune::{El, el, row, text};
use std::rc::Rc;

/// What a name that is nothing, once the app layer has made it safe, is called on a screen (the web copy's word).
pub const NO_NAME: &str = "(no name)";

/// The widest the actor's name gets before it is cut: four of the control steps.
const ACTOR_WIDTH: f32 = 4.0 * size::CONTROL_SM;

/// How the panel hands an action to the host.
pub type Send<S> = Rc<dyn Fn(&mut S, Action)>;

/// The words of a node's kind, for a screen reader.
fn kind_words(kind: NodeKind) -> &'static str {
    match kind {
        NodeKind::Frame => "Frame",
        NodeKind::Rect => "Rectangle",
        NodeKind::Ellipse => "Ellipse",
        NodeKind::Text => "Text",
        NodeKind::Shader => "Shader",
    }
}

/// The name a row shows: the app layer's, or a word for one that is nothing.
pub fn shown_name(r: &LayerRow) -> &str {
    if r.name.is_empty() { NO_NAME } else { &r.name }
}

/// The button that folds or unfolds a node's children: at least a control-small square, named for what it does to which node.
fn disclosure<S: 'static>(theme: Theme, r: &LayerRow, send: &Send<S>) -> El {
    let id = r.id.clone();
    let send = Rc::clone(send);
    let face = if r.collapsed { ">" } else { "v" };
    let verb = if r.collapsed { "Expand" } else { "Collapse" };
    el().key(format!("fold-{}", r.id))
        .role("button")
        .label(format!("{verb} {}", shown_name(r)))
        .expanded(!r.collapsed)
        .size(size::CONTROL_SM, size::CONTROL_MD)
        .center()
        .focusable(true)
        .press_on_return()
        .focus_ring(
            stroke::FOCUS,
            stroke::FOCUS_OFFSET,
            colour(theme, Colour::Selection),
        )
        .on_press(move |s: &mut S| send(s, Action::ToggleCollapsed { id: id.clone() }))
        .child(
            text(face)
                .font(caption())
                .color(colour(theme, Colour::TextMuted))
                .a11y_hidden(),
        )
}

/// The place a disclosure would take, for a node with none, so the markers of a level line up.
fn spacer() -> El {
    el().size(size::CONTROL_SM, size::CONTROL_MD)
}

/// The row of `r`. `own` is the actor of this window: its own changes carry no label.
pub(crate) fn tree_row<S: 'static>(theme: Theme, r: &LayerRow, own: &str, send: &Send<S>) -> El {
    let name = shown_name(r);
    let (ink, icon) = if r.selected {
        (Colour::SelectionText, Colour::TextMuted)
    } else {
        (Colour::TextSecondary, Colour::IconMuted)
    };
    let who = r.actor.as_ref().filter(|a| a.actor != own);
    let mut words = kind_words(r.kind).to_owned();
    if let Some(a) = who {
        words = format!("{words}. Last changed by {}", a.name);
    }
    let (id, press) = (r.id.clone(), Rc::clone(send));
    let style = if r.selected { label_strong() } else { label() };
    let mut pick = row()
        .key(format!("pick-{}", r.id))
        .role("button")
        .label(name)
        .description(words)
        .focus_selected(r.selected)
        .focusable(true)
        // Return presses the row as Space does (the web page's row is a button), and Tab stops are unchanged.
        .press_on_return()
        // The ring of the kit's controls (`bound::kit`: `focus_width`, `focus_offset`, `border_focus`) from the same three tokens: a row
        // is not a kit control, so it sets the ring itself.
        .focus_ring(
            stroke::FOCUS,
            stroke::FOCUS_OFFSET,
            colour(theme, Colour::Selection),
        )
        .grow(1.0)
        .h(size::CONTROL_MD)
        .min_w(0.0)
        .center_y()
        .gap(space::S2)
        .pr(space::S2)
        .on_press_tx(move |s: &mut S, tx| {
            // Shift adds the node to the selection or takes it out, as the web copy does; a plain press replaces it.
            let action = if tx.mods().shift {
                Action::ToggleSelect { id: id.clone() }
            } else {
                Action::Select {
                    ids: vec![id.clone()],
                }
            };
            press(s, action);
        })
        .child(marker::kind(theme, r.kind, icon))
        .child(
            text(name.to_owned())
                .key(format!("name-{}", r.id))
                .font(style)
                .color(colour(theme, ink))
                .truncate()
                .grow(1.0)
                .a11y_hidden(),
        );
    if let Some(a) = who {
        let tone = if r.selected {
            Colour::SelectionText
        } else {
            Colour::TextMuted
        };
        pick = pick.child(
            row()
                .key(format!("actor-{}", r.id))
                .center_y()
                .gap(space::S1)
                .max_w(ACTOR_WIDTH)
                .child(
                    text(a.name.clone())
                        .key(format!("actor-name-{}", r.id))
                        .font(caption())
                        .color(colour(theme, tone))
                        .truncate()
                        .a11y_hidden(),
                )
                .child(marker::dot(theme, a.tone)),
        );
    }
    let lead = if r.has_children {
        disclosure(theme, r, send)
    } else {
        spacer()
    };
    let line = row()
        .key(row_key(&r.id))
        .role("listitem")
        .w_full()
        .h(size::CONTROL_MD)
        .center_y()
        .pl(space::S2 + r.depth as f32 * space::S5)
        .radius(radius::SM)
        .hover_fill(colour(theme, Colour::Hairline))
        .child(lead)
        .child(pick);
    if r.selected {
        line.fill(effect(theme, Effect::SelectionBg))
    } else {
        line
    }
}
