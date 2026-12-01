//! The Activity panel of the Rune front end (E8.3.6): one lane for each actor with its batches newest first, then the checkpoints. It is
//! the Rune copy of `packages/web-activity` and draws what `AppState` says (`activity`, `checkpoints`, `checkpoints_status`,
//! `can_create_checkpoint`, `confirm`) and sends [`Out`]: an `Action` for the app layer, or the opening or folding of a lane, which is
//! the panel's own view state ([`PanelUi`], held by the host, as the web panel holds it in the component).
//!
//! The crate holds no state of the product and no rule (U2). The lanes, their order, the counts, which row may be reverted and the
//! question being asked are the app layer's; the notes, the actors and the node names of a summary were made safe once where they
//! enter the app layer (rule U9: the note by `meldframe-activity`'s `Note`, which refuses a hidden character, and the actor by the
//! strict profile), so nothing here cleans a text and a row is drawn from the rows alone.
//!
//! This branch adds the checkpoints; the question before a Revert or a Restore and the status line come in the next ones.

mod batch;
mod checkpoints;
mod lane;
mod ui;
mod words;

pub use batch::Send;
pub use ui::{Out, PanelUi};
pub use words::*;

use meldframe_app_model::{Action, ActivityState, Checkpoint, CheckpointsStatus, Confirm};
use meldframe_ui_rune::bound::{self, Colour, Theme, colour, space};
use meldframe_ui_rune::controls::Badge;
use rune::{El, col, row, text};
use std::rc::Rc;

/// What the panel draws.
#[derive(Debug, Clone, Copy)]
pub struct Props<'a> {
    pub theme: Theme,
    pub activity: &'a ActivityState,
    pub checkpoints: &'a [Checkpoint],
    pub can_create: bool,
    pub status: CheckpointsStatus,
    /// The actor of this window: its lane is called You.
    pub own: &'a str,
    /// The question being asked, or none: drawn from the next branch on.
    pub confirm: Option<&'a Confirm>,
    pub ui: &'a PanelUi,
    /// The zone the clock is written in, minutes east of UTC.
    pub utc_offset_min: i32,
}

/// The count on the Activity tab of the right card: unknown (drawn `?`) while the app layer has not been told, never nothing or zero,
/// else the number (zero draws nothing, as the tab does).
pub fn tab_badge(unreviewed: Option<u32>) -> Badge {
    match unreviewed {
        None => Badge::Unknown,
        Some(n) => Badge::Count(n),
    }
}

/// What the badge counts, which follows the number in the tab's name for a reader who does not see its colour.
pub fn tab_badge_label(unreviewed: Option<u32>) -> &'static str {
    if unreviewed == Some(1) {
        "batch to review"
    } else {
        "batches to review"
    }
}

/// A heading of a section.
fn section(theme: Theme, key: &'static str, title: &'static str) -> El {
    text(title)
        .key(key)
        .role("heading")
        .font(bound::label_strong())
        .color(colour(theme, Colour::TextStrong))
        .py(space::S2)
}

/// The panel: the status region, Recent work (the count to review, the lanes, older batches) and Checkpoints.
pub fn panel<S: 'static>(props: Props<'_>, send: impl Fn(&mut S, Out) + 'static) -> El {
    let send: Send<S> = Rc::new(send);
    let theme = props.theme;
    let k = bound::shared_kit(theme);
    let c = |role| colour(theme, role);
    let lanes = lane_views(props.activity, props.own);
    let mut recent = col().key("recent-work").w_full().gap(space::S2);
    if let Some(line) = review_count_line(props.activity.unreviewed_count) {
        let unknown = props.activity.unreviewed_count.is_none();
        recent = recent.child(text(line).key("review-count").font(bound::label()).color(c(
            if unknown {
                Colour::TextMuted
            } else {
                Colour::TextSecondary
            },
        )));
    }
    if lanes.is_empty() {
        recent = recent.child(
            text("Nothing yet. When an agent or a person changes the file, the work shows here, one lane for each.")
                .key("activity-empty")
                .font(bound::label())
                .color(c(Colour::TextMuted)),
        );
    }
    for lane in lane::lanes(
        theme,
        &k,
        &send,
        &lanes,
        props.activity,
        props.ui,
        props.utc_offset_min,
    ) {
        recent = recent.child(lane);
    }
    if props.activity.has_older {
        recent = recent.child(row().w_full().child(batch::small(
            &k,
            &send,
            "older".to_owned(),
            "Show older batches",
            Out::Action(Action::LoadOlderBatches {}),
            true,
        )));
    }
    col()
        .key("activity")
        .w_full()
        .px(space::S3)
        .pb(space::S3)
        .gap(space::S2)
        .child(section(theme, "recent-title", "Recent work"))
        .child(recent)
        .child(section(theme, "checkpoints-title", "Checkpoints"))
        .child(checkpoints::list(theme, &k, &send, props.checkpoints))
}
