//! The Activity panel of the Rune front end (E8.3.6): one lane for each actor with its batches newest first, then the checkpoints. It is
//! the Rune copy of `packages/web-activity` and draws what `AppState` says (`activity`, `checkpoints`, `checkpoints_status`,
//! `can_create_checkpoint`, `confirm`) and sends [`Out`]: an `Action` for the app layer, or the opening or folding of a lane, which is
//! the panel's own view state ([`PanelUi`], held by the host, as the web panel holds it in the component).
//!
//! The crate holds no state of the product and no rule (U2). The lanes, their order, the counts, which row may be reverted and the
//! question being asked are the app layer's; the notes, the actors and the node names of a summary were made safe once where they
//! enter the app layer (rule U9: the note by `Note::clean` of `meldframe-activity`, which cuts hidden characters and controls, the
//! marks past a run, the line breaks past three and the length past 500 characters, where `Note::parse` would refuse; the node names
//! by `meldframe_text::label` in the summary of a row; the actor by the strict profile, which drops a header whose actor holds a
//! hidden character), so nothing here cleans a text and a row is drawn from the rows alone. `tests/app.rs` feeds a note, actors and node
//! names with U+202E and U+200B through the real app layer and asks the trees for them.
//!
//! Known limit: the keys of the lanes, batches and checkpoints are their places (`lane-head-{i}`, `revert-{lane}-{batch}`,
//! `restore-{i}`). A new batch that moves a lane or a row while the question is open leaves the question as it is (the app layer holds
//! it, by actor and prefix or by checkpoint id), but the focus that went to Cancel is not given back to the control that opened it: it
//! is given back to nothing (`tests/question.rs`, `a_question_stays_while_the_lanes_move_but_the_focus_is_not_given_back`). Keys by
//! actor and prefix (and checkpoint id) on the lane, the row and the two buttons give it back; that was tried and not kept, because it
//! renames every key the tests and the goldens use. A lane the person never opened or folded is open only while it is first, so a new
//! lane above it folds it.
//!
//! The question before a Revert or a Restore is the kit's Dialog, put in the layer the host mounts over the page (`controls::mount`).

mod batch;
mod checkpoints;
mod dialog;
mod lane;
mod message;
mod ui;
mod words;

pub use batch::Send;
pub use message::*;
pub use ui::{Out, PanelUi};
pub use words::*;

use meldframe_app_model::{Action, ActivityState, Checkpoint, CheckpointsStatus, Confirm};
use meldframe_ui_rune::bound::{self, Colour, Theme, colour, radius, space};
use meldframe_ui_rune::controls::Badge;
use meldframe_ui_rune::controls::Kit;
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
    /// The question being asked, or none.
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

/// The status region: always on the page, and the line is put into it, because a region that appears together with its text is not
/// announced. The tone is told by the fill and by the words, never by the colour alone.
fn status_line(theme: Theme, ui: &PanelUi) -> El {
    let region = col().key("activity-message").role("status").w_full();
    let Some(m) = &ui.message else { return region };
    let fill = match m.tone {
        Tone::Warning => Colour::WarningBg,
        Tone::Info => Colour::Field,
    };
    region.child(
        row()
            .key("message-line")
            .w_full()
            .px(space::S3)
            .py(space::S2)
            .radius(radius::MD)
            .fill(colour(theme, fill))
            .child(
                text(m.text.clone())
                    .key("message-text")
                    .font(bound::label())
                    .color(colour(theme, Colour::TextStrong)),
            ),
    )
}

/// Create checkpoint: a button where this caller may make one, and the reason in text where not (a list that has not loaded and a
/// server with no checkpoints are not the person's doing). It sends no name: the field for one needs the typed text path (E8.3.4).
fn create<S: 'static>(theme: Theme, k: &Kit, send: &Send<S>, props: Props<'_>) -> El {
    let mut out = col()
        .key("checkpoint-new")
        .w_full()
        .gap(space::S2)
        .child(row().w_full().child(batch::small(
            k,
            send,
            "checkpoint-create".to_owned(),
            "Create checkpoint",
            Out::Action(Action::CreateCheckpoint {
                label: String::new(),
            }),
            props.can_create,
        )));
    if let Some(why) = create_why_not(props.can_create, props.status) {
        out = out.child(
            text(why)
                .key("checkpoint-create-why")
                .font(bound::caption())
                .color(colour(theme, Colour::TextMuted)),
        );
    }
    out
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

/// The panel: the status region, Recent work (the count to review, the lanes, older batches) and Checkpoints. The question being
/// asked, if any, goes in `layer`, which the host mounts over the page.
pub fn panel<S: 'static>(
    props: Props<'_>,
    send: impl Fn(&mut S, Out) + 'static,
    layer: &mut Vec<El>,
) -> El {
    let send: Send<S> = Rc::new(send);
    let theme = props.theme;
    let k = bound::shared_kit(theme);
    let c = |role| colour(theme, role);
    dialog::question(&props, &k, &send, layer);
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
        .child(status_line(theme, props.ui))
        .child(section(theme, "recent-title", "Recent work"))
        .child(recent)
        .child(section(theme, "checkpoints-title", "Checkpoints"))
        .child(create(theme, &k, &send, props))
        .child(checkpoints::list(theme, &k, &send, props.checkpoints))
}
