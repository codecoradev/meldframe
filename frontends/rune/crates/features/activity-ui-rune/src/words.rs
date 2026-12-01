//! The words of the panel and the small rules that join and word what `AppState::activity` says.
//!
//! They are a lane's line, a batch's heading and status, the summary, the clock, the review state in words, the checkpoint names, why
//! Create cannot be used, and what the last refusal, revert or restore says. Pure, and no rule of the product: the lanes, their order, the counts and which row may be
//! reverted are the app layer's (ADR-0021). The words are the web copy's (`packages/web-activity/src/view.ts`), which stays as it is
//! until E8.6, so a change of one is a change of the other, except for one line: [`create_why_not`] says "You may not make
//! checkpoints in this file." where the web copy says "This account may not ...", because `account` is a word `GLOSSARY.md` avoids.

use meldframe_app_model::{
    ActivityLane, ActivityState, BatchRow, BatchStatus, BatchSummary, Checkpoint, CheckpointKind,
    CheckpointsStatus, LaneKind, LaneState, ReviewState,
};

/// "1 change", "2 changes".
pub fn plural(n: usize, one: &str, many: &str) -> String {
    format!("{n} {}", if n == 1 { one } else { many })
}

/// The key of a batch: its actor and key prefix, the two that name it (two actors may use one prefix).
pub fn same_batch(r: &BatchRow, actor: &str, prefix: &str) -> bool {
    r.actor == actor && r.key_prefix == prefix
}

/// A lane with the rows that belong to it.
#[derive(Debug, Clone)]
pub struct LaneView<'a> {
    pub lane: &'a ActivityLane,
    /// What the lane is called: the actor's name from the actor view, or `You` for the actor of this window.
    pub name: String,
    pub kind_words: &'static str,
    pub state_words: &'static str,
    /// The lane's batches, newest first, as the app layer gave them; a prefix the rows do not hold (cut at the row limit) is left out.
    pub rows: Vec<&'a BatchRow>,
}

/// The lanes with their rows.
pub fn lane_views<'a>(a: &'a ActivityState, own: &str) -> Vec<LaneView<'a>> {
    a.lanes
        .iter()
        .map(|l| LaneView {
            lane: l,
            name: if l.actor == own {
                "You".to_owned()
            } else {
                l.view.name.clone()
            },
            kind_words: match l.view.kind {
                LaneKind::Agent => "Agent",
                LaneKind::Person => "Person",
            },
            state_words: match l.state {
                LaneState::Working => "working",
                LaneState::Quiet => "quiet",
                LaneState::Idle => "idle",
            },
            rows: l
                .batches
                .iter()
                .filter_map(|k| a.rows.iter().find(|r| same_batch(r, &l.actor, k)))
                .collect(),
        })
        .collect()
}

/// The line under a lane's name: its kind, its state and its counts.
pub fn lane_summary(l: &LaneView<'_>) -> String {
    let mut parts = vec![
        l.kind_words.to_owned(),
        l.state_words.to_owned(),
        plural(l.lane.ops as usize, "change", "changes"),
    ];
    if !l.lane.batches.is_empty() {
        parts.push(plural(l.lane.batches.len(), "batch", "batches"));
    }
    parts.join(", ")
}

/// "Batch 3", or the words for a row with no header.
pub fn batch_heading(r: &BatchRow) -> String {
    match r.n {
        Some(n) => format!("Batch {n}"),
        None => "Batch without a number".to_owned(),
    }
}

/// How far the batch got.
pub fn status_words(r: &BatchRow) -> String {
    match r.status {
        BatchStatus::Applied => "Applied".to_owned(),
        BatchStatus::Partial => match r.commands {
            Some(c) => format!("{} of {c} applied", r.written),
            None => format!("{} applied", r.written),
        },
        BatchStatus::Building => "Arriving".to_owned(),
        BatchStatus::Headerless => "No header: no number, note or review".to_owned(),
    }
}

/// "2 added, 1 changed: Hero, Title"; none for a row made from a header alone (its ops are not held).
pub fn summary_words(s: Option<&BatchSummary>) -> Option<String> {
    let s = s?;
    let counts: Vec<String> = [
        (s.added, "added"),
        (s.changed, "changed"),
        (s.removed, "removed"),
    ]
    .into_iter()
    .filter(|(n, _)| *n != 0)
    .map(|(n, w)| format!("{n} {w}"))
    .collect();
    if counts.is_empty() {
        return Some("No node changed".to_owned());
    }
    Some(if s.names.is_empty() {
        counts.join(", ")
    } else {
        format!("{}: {}", counts.join(", "), s.names.join(", "))
    })
}

/// The time of day as the board writes it, `10:42:31`, in the zone `utc_offset_min` minutes east of UTC (the shell knows its
/// own; a test passes none).
pub fn clock_text(ms: u64, utc_offset_min: i32) -> String {
    let day = 86_400_i64;
    let secs =
        (i64::try_from(ms / 1000).unwrap_or(0) + i64::from(utc_offset_min) * 60).rem_euclid(day);
    format!(
        "{:02}:{:02}:{:02}",
        secs / 3600,
        secs % 3600 / 60,
        secs % 60
    )
}

/// The review state of a batch in words: everyone sees it, and it is never only a colour.
pub fn review_words(s: ReviewState) -> &'static str {
    match s {
        ReviewState::Unreviewed => "Not reviewed",
        ReviewState::Accepted => "Accepted",
        ReviewState::NeedsReview => "Needs review",
    }
}

/// Who last changed the review state and when: the full actor (a bare name can be another actor's), and "last changed by", never
/// "unreviewed by", since after a clear the server still names the person who cleared it.
pub fn reviewed_by(r: &BatchRow, utc_offset_min: i32) -> Option<String> {
    let by = r.reviewed_by.as_ref()?;
    Some(match r.reviewed_at_ms {
        Some(at) => format!("Last changed by {by} at {}", clock_text(at, utc_offset_min)),
        None => format!("Last changed by {by}"),
    })
}

/// The controls of one row: the states other than its own, and none unless this person may review and the row has a number.
pub fn review_choices(r: &BatchRow, can_review: bool) -> Vec<(ReviewState, &'static str)> {
    if !can_review || r.n.is_none() {
        return Vec::new();
    }
    [
        (ReviewState::Accepted, "Accept"),
        (ReviewState::NeedsReview, "Needs review"),
        (ReviewState::Unreviewed, "Clear"),
    ]
    .into_iter()
    .filter(|(s, _)| *s != r.review)
    .collect()
}

/// What a checkpoint is called: the person's label, or words for the ones the server took on its own.
pub fn checkpoint_words(c: &Checkpoint) -> String {
    let who = c.about.as_ref().map_or("an actor", |a| a.name.as_str());
    match c.kind {
        CheckpointKind::Manual => match c.label.as_deref() {
            Some(l) if !l.is_empty() => l.to_owned(),
            _ => "Checkpoint".to_owned(),
        },
        CheckpointKind::RunStart => format!("Before {who}'s run"),
        CheckpointKind::BeforeRevert => format!("Before reverting {who}'s batch"),
        CheckpointKind::BeforeRestore => "Before a restore".to_owned(),
    }
}

/// Who made a manual checkpoint, for a second line.
pub fn checkpoint_by(c: &Checkpoint) -> Option<String> {
    match (&c.kind, &c.by) {
        (CheckpointKind::Manual, Some(by)) => Some(format!("Made by {}", by.name)),
        _ => None,
    }
}

/// Why Create checkpoint cannot be used, by what the app knows: nothing is blamed on the person for a list that is not there.
/// The one line that is not the web copy's: `packages/web-activity/src/view.ts` still says "This account may not ...", and `account` is
/// under `_Avoid_` in `GLOSSARY.md` (Workspace). The web copy and its tests are not touched here; they are reworded with the rest of the
/// web copies at E8.6, and until then this line is the one place where the two differ.
pub fn create_why_not(can_create: bool, status: CheckpointsStatus) -> Option<&'static str> {
    if can_create {
        return None;
    }
    Some(match status {
        CheckpointsStatus::Unread => "The checkpoints have not loaded yet.",
        CheckpointsStatus::Absent => "This server does not keep checkpoints.",
        CheckpointsStatus::Loaded => "You may not make checkpoints in this file.",
    })
}

/// The count on the Activity tab: unknown while the app has not been told, else the number (zero draws nothing).
pub fn review_count_line(unreviewed: Option<u32>) -> Option<String> {
    match unreviewed {
        None => Some("Batches to review: Unknown. The list of batches has not loaded.".to_owned()),
        Some(0) => None,
        Some(n) => Some(format!(
            "{n} {} to review",
            if n == 1 { "batch" } else { "batches" }
        )),
    }
}
