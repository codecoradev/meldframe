//! One batch of a lane: its number, how far it got, the time, what it did, the agent's note, the review state, and Show and Revert.
//!
//! The note is text an agent wrote: it is drawn as text only, whole (the app layer cuts it to at most 500 characters and 3 line breaks
//! with no hidden character, `Note::clean`, so it cannot take over the card), attributed to its full actor and in quotation marks. Which row may be
//! reverted, and whether a revert would still change anything, is what the app layer says (`revertable`, `in_effect`).

use crate::ui::Out;
use crate::words::{
    batch_heading, clock_text, review_choices, review_words, reviewed_by, status_words,
    summary_words,
};
use meldframe_app_model::{Action, ActivityOp, BatchRef, BatchRow, ReviewState};
use meldframe_ui_rune::bound::{self, Colour, Effect, Theme, colour, effect, radius, space};
use meldframe_ui_rune::controls::{Button, Kit, Size};
use rune::{El, col, row, text};
use std::rc::Rc;

/// How the panel hands a request to the host.
pub type Send<S> = Rc<dyn Fn(&mut S, Out)>;

/// The batch a row names, for the actions.
fn reference(r: &BatchRow) -> BatchRef {
    BatchRef {
        actor: r.actor.clone(),
        key_prefix: r.key_prefix.clone(),
    }
}

/// A small kit button that sends `out` when pressed, with a key made for it (the kit's builder takes a fixed one, so the key is put
/// on the element it built).
pub(crate) fn small<S: 'static>(
    k: &Kit,
    send: &Send<S>,
    key: String,
    label: &str,
    out: Out,
    enabled: bool,
) -> El {
    let send = Rc::clone(send);
    Button::new("button", label)
        .size(Size::Small)
        .disabled(!enabled)
        .on_press(move |s: &mut S| send(s, out.clone()))
        .build(k)
        .key(key)
}

/// The batch card. `li` and `bi` are the lane's and the batch's place, which make its keys; `selected` is the row Show marked.
#[allow(clippy::too_many_arguments)]
pub(crate) fn card<S: 'static>(
    theme: Theme,
    k: &Kit,
    send: &Send<S>,
    r: &BatchRow,
    (li, bi): (usize, usize),
    selected: bool,
    can_review: bool,
    utc_offset_min: i32,
) -> El {
    let c = |role| colour(theme, role);
    let heading = batch_heading(r);
    let line = |t: String, key: String| {
        text(t)
            .key(key)
            .font(bound::label())
            .color(c(Colour::TextSecondary))
    };
    let mut card = col()
        .key(format!("batch-{li}-{bi}"))
        .role("group")
        .label(heading.clone())
        .w_full()
        .gap(space::S2)
        .px(space::S3)
        .py(space::S2)
        .radius(radius::MD)
        .border(
            1.0,
            c(if selected {
                Colour::Selection
            } else {
                Colour::Hairline
            }),
        )
        .fill(if selected {
            effect(theme, Effect::SelectionBg)
        } else {
            c(Colour::Field)
        });
    if selected {
        // The web copy sets `aria-current` on it; Rune has no such state, so the card says it in words: the border and the fill are
        // not the only mark.
        card = card.description("Shown on the canvas");
    }
    card = card.child(
        row()
            .w_full()
            .gap(space::S2)
            .justify_between()
            .child(
                text(heading.clone())
                    .key(format!("heading-{li}-{bi}"))
                    .font(bound::label_strong())
                    .color(c(Colour::TextStrong)),
            )
            .child(
                text(clock_text(r.at_ms, utc_offset_min))
                    .key(format!("clock-{li}-{bi}"))
                    .font(bound::caption())
                    .color(c(Colour::TextMuted)),
            ),
    );
    card = card.child(line(status_words(r), format!("status-{li}-{bi}")));
    if r.in_effect == Some(false) {
        card = card.child(line(
            "Not in effect any more: what it wrote was written again since, or it was reverted."
                .to_owned(),
            format!("not-in-effect-{li}-{bi}"),
        ));
    }
    if r.n.is_some() {
        let tone = if r.review == ReviewState::NeedsReview {
            (Colour::ReviewBg, Colour::ReviewText)
        } else {
            (Colour::Control, Colour::TextSecondary)
        };
        let mut meta = row().w_full().gap(space::S2).center_y().flex_wrap().child(
            row()
                .key(format!("review-{li}-{bi}"))
                .px(space::S2)
                .radius(radius::PILL)
                .fill(c(tone.0))
                .child(
                    text(review_words(r.review))
                        .font(bound::caption())
                        .color(c(tone.1)),
                ),
        );
        if let Some(by) = reviewed_by(r, utc_offset_min) {
            meta = meta.child(
                text(by)
                    .key(format!("review-by-{li}-{bi}"))
                    .font(bound::caption())
                    .color(c(Colour::TextMuted)),
            );
        }
        card = card.child(meta);
    }
    if let Some(s) = summary_words(r.summary.as_ref()) {
        card = card.child(
            text(s)
                .key(format!("summary-{li}-{bi}"))
                .font(bound::label())
                .color(c(Colour::Text)),
        );
    }
    if let Some(note) = &r.note {
        card = card.child(
            col()
                .key(format!("note-{li}-{bi}"))
                .role("figure")
                .label(format!("Agent note from {}", r.actor))
                .w_full()
                .gap(space::S1)
                .child(
                    text(format!("Agent note from {}", r.actor))
                        .key(format!("note-from-{li}-{bi}"))
                        .font(bound::caption())
                        .color(c(Colour::TextMuted)),
                )
                .child(
                    text(format!("\u{201c}{note}\u{201d}"))
                        .key(format!("note-text-{li}-{bi}"))
                        .font(bound::label())
                        .color(c(Colour::Text)),
                ),
        );
    }
    let mut actions = row()
        .w_full()
        .gap(space::S2)
        .center_y()
        .flex_wrap()
        .child(small(
            k,
            send,
            format!("show-{li}-{bi}"),
            "Show",
            Out::Action(Action::SelectBatch {
                batch: reference(r),
            }),
            r.can_show,
        ));
    if r.revertable {
        actions = actions.child(small(
            k,
            send,
            format!("revert-{li}-{bi}"),
            "Revert",
            Out::Action(Action::Activity {
                op: ActivityOp::AskRevert {
                    batch: reference(r),
                },
            }),
            true,
        ));
    } else if r.n.is_some() {
        actions = actions.child(
            text("Cannot be reverted from this page.")
                .key(format!("not-revertable-{li}-{bi}"))
                .font(bound::caption())
                .color(c(Colour::TextMuted)),
        );
    }
    card = card.child(actions);
    let choices = review_choices(r, can_review);
    if !choices.is_empty() {
        let mut group = row()
            .key(format!("review-set-{li}-{bi}"))
            .role("group")
            .label(format!("Review {heading}"))
            .w_full()
            .gap(space::S2)
            .center_y()
            .flex_wrap();
        for (state, label) in choices {
            let key = format!("review-{}-{li}-{bi}", format!("{state:?}").to_lowercase());
            let b = small(
                k,
                send,
                key,
                label,
                Out::Action(Action::SetBatchReview {
                    batch: reference(r),
                    state,
                }),
                true,
            )
            .label(format!("{label}: {heading}"));
            group = group.child(b);
        }
        card = card.child(group);
    }
    card
}
