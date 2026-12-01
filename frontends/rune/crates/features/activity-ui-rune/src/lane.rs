//! One lane: an actor's header (the disclosure, the dot of its tone, its name, and a line of kind, state and counts) and, when the
//! lane is open, its batches newest first, or, for a lane whose batches the app holds no row for, the stretches of work it did.

use crate::batch::{Send, card};
use crate::keys;
use crate::ui::{Out, PanelUi};
use crate::words::{LaneView, clock_text, lane_summary, plural};
use meldframe_app_model::{ActivityState, ActorTone};
use meldframe_ui_rune::bound::{self, Colour, Theme, colour, radius, size, space, stroke};
use meldframe_ui_rune::controls::Kit;
use rune::{El, col, el, row, text};
use std::rc::Rc;

/// The colour role of an actor's tone: a person has one, an agent one of three (the app layer picks, nothing is hashed here).
pub(crate) fn tone(t: ActorTone) -> Colour {
    match t {
        ActorTone::Person => Colour::Person,
        ActorTone::Agent1 => Colour::Agent1,
        ActorTone::Agent2 => Colour::Agent2,
        ActorTone::Agent3 => Colour::Agent3,
    }
}

/// The header of a lane: one button that opens or folds it, named for what it does to which lane, with its summary under the name.
fn header<S: 'static>(theme: Theme, l: &LaneView<'_>, open: bool, send: &Send<S>) -> El {
    let c = |role| colour(theme, role);
    let (actor, press) = (l.lane.actor.clone(), Rc::clone(send));
    let id = |kind: &str| keys::lane(kind, &l.lane.actor);
    el().key(id("lane-head"))
        .role("button")
        .label(format!(
            "{} {}, {}",
            if open { "Fold" } else { "Open" },
            l.name,
            lane_summary(l)
        ))
        .expanded(open)
        .focusable(true)
        .focus_ring(stroke::FOCUS, stroke::FOCUS_OFFSET, c(Colour::Selection))
        .w_full()
        .min_h(size::CONTROL_LG)
        .py(space::S1)
        .radius(radius::MD)
        .hover_fill(c(Colour::Control))
        // Space and Return both press it, as the kit's buttons and the web copy's native button do.
        .press_on_return()
        .on_press(move |s: &mut S| {
            press(
                s,
                Out::Lane {
                    actor: actor.clone(),
                    open: !open,
                },
            )
        })
        .child(
            col()
                .w_full()
                .gap(space::S1)
                .child(
                    row()
                        .w_full()
                        .center_y()
                        .gap(space::S2)
                        .child(
                            text(if open { "v" } else { ">" })
                                .font(bound::caption())
                                .color(c(Colour::IconMuted))
                                .w(size::CONTROL_SM)
                                .center()
                                .a11y_hidden(),
                        )
                        .child(
                            el().key(id("lane-dot"))
                                .size(space::S2, space::S2)
                                .radius(radius::PILL)
                                .fill(c(tone(l.lane.view.tone)))
                                .a11y_hidden(),
                        )
                        .child(
                            text(l.name.clone())
                                .key(id("lane-name"))
                                .font(bound::label_strong())
                                .color(c(Colour::TextStrong))
                                .truncate()
                                .grow(1.0)
                                .a11y_hidden(),
                        ),
                )
                .child(
                    text(lane_summary(l))
                        .key(id("lane-summary"))
                        .font(bound::caption())
                        .color(c(Colour::TextMuted))
                        .pl(size::CONTROL_SM + space::S2 + space::S2 + space::S2)
                        .a11y_hidden(),
                ),
        )
}

/// The lanes of the panel, each as a column.
#[allow(clippy::too_many_arguments)]
pub(crate) fn lanes<S: 'static>(
    theme: Theme,
    k: &Kit,
    send: &Send<S>,
    lanes: &[LaneView<'_>],
    activity: &ActivityState,
    ui: &PanelUi,
    utc_offset_min: i32,
) -> Vec<El> {
    lanes
        .iter()
        .enumerate()
        .map(|(i, l)| {
            let open = ui.lane_open(&l.lane.actor, i);
            let id = |kind: &str| keys::lane(kind, &l.lane.actor);
            let mut lane = col()
                .key(id("lane"))
                .role("group")
                .label(format!("{} lane", l.name))
                .w_full()
                .gap(space::S2)
                .child(header(theme, l, open, send));
            if open && !l.rows.is_empty() {
                let mut list = col().key(id("lane-body")).w_full().gap(space::S2);
                for r in &l.rows {
                    let selected = activity
                        .selected
                        .as_ref()
                        .is_some_and(|b| b.actor == r.actor && b.key_prefix == r.key_prefix);
                    list = list.child(card(
                        theme,
                        k,
                        send,
                        r,
                        selected,
                        activity.can_review,
                        utc_offset_min,
                    ));
                }
                lane = lane.child(list);
            } else if open {
                let mut runs = col()
                    .key(id("lane-runs"))
                    .w_full()
                    .gap(space::S1)
                    .pl(space::S5);
                for stretch in &l.lane.runs {
                    runs = runs.child(
                        text(format!(
                            "{} to {}: {}",
                            clock_text(stretch.start_ms, utc_offset_min),
                            clock_text(stretch.end_ms, utc_offset_min),
                            plural(stretch.ops as usize, "change", "changes")
                        ))
                        .font(bound::label())
                        .color(colour(theme, Colour::TextSecondary)),
                    );
                }
                lane = lane.child(runs);
            }
            lane
        })
        .collect()
}
