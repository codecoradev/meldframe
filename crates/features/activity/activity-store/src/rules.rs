//! The rules every adapter of the batch store applies: what a store refuses before it writes, the caps, and how a header is made and merged.

use super::{ActivityError, Caps, NoteOutcome, Query};
use meldframe_activity::{
    ACTOR_HEADERS, FILE_HEADERS, Header, MAX_COUNT, MAX_PAGE, MAX_TOOL, NewBatch, Review,
    WORKSPACE_HEADERS,
};

fn invalid(why: impl Into<String>) -> ActivityError {
    ActivityError::Invalid(why.into())
}

/// An actor string: the rule of `meldframe_text::actor` (1 to `MAX_ACTOR` bytes, no control or hidden character, no
/// run of stacked marks), the one the tools, the second check of the app layer and every other entry apply.
pub fn check_actor(actor: &str) -> Result<(), ActivityError> {
    meldframe_text::actor(actor).map_err(|e| invalid(format!("an actor {e}")))
}

/// What a store refuses before it writes: a name that does not fit, a count out of range, sequence numbers that run
/// backwards. The actor, the key prefix and the tool are held to the rules of `meldframe_text` (`actor`, `key`,
/// `plain`), which count characters and bytes together.
pub fn check_batch(b: &NewBatch) -> Result<(), ActivityError> {
    check_actor(&b.actor)?;
    meldframe_text::key(&b.key_prefix).map_err(|e| invalid(format!("a key prefix {e}")))?;
    meldframe_text::plain(&b.tool, MAX_TOOL, MAX_TOOL)
        .map_err(|e| invalid(format!("a tool name {e}")))?;
    // With `known` given the count of the call is `known` and `written` adds nothing, so it may not pass it.
    let count = b.known.unwrap_or(b.written);
    if b.commands == 0
        || b.commands > MAX_COUNT
        || count > b.commands
        || b.known.is_some_and(|k| b.written > k)
    {
        return Err(invalid(format!(
            "a batch has 1 to {MAX_COUNT} commands and has written at most that many (and no more than known)"
        )));
    }
    if b.first_seq > b.last_seq {
        return Err(invalid("first_seq is above last_seq"));
    }
    // The database holds these as bigint: a larger value is refused, never cut.
    if [b.first_seq, b.last_seq, b.at_ms]
        .iter()
        .any(|v| *v > MAX_DB_INT)
    {
        return Err(invalid(format!(
            "a sequence number or a time is at most {MAX_DB_INT}"
        )));
    }
    Ok(())
}

/// The largest sequence number or time a header holds: what a Postgres `bigint` holds.
pub const MAX_DB_INT: u64 = i64::MAX as u64;

/// A page size: 1 to [`MAX_PAGE`].
pub fn check_query(q: &Query) -> Result<(), ActivityError> {
    if q.limit == 0 || q.limit > MAX_PAGE {
        return Err(invalid(format!("a page is 1 to {MAX_PAGE} batches")));
    }
    Ok(())
}

/// The cap a new header of `actor` would pass, if any, given how many headers `actor` has in the file, the file has
/// and the workspace has. The same order in every adapter: actor, file, workspace.
pub fn cap_reached(
    caps: &Caps,
    actor: usize,
    file: usize,
    workspace: usize,
) -> Option<ActivityError> {
    let full = |limit, what| Some(ActivityError::Full { limit, what });
    if actor >= caps.per_actor {
        full(caps.per_actor, ACTOR_HEADERS)
    } else if file >= caps.per_file {
        full(caps.per_file, FILE_HEADERS)
    } else if workspace >= caps.per_workspace {
        full(caps.per_workspace, WORKSPACE_HEADERS)
    } else {
        None
    }
}

/// What an update of a header by a later call of its batch does, for every adapter: `commands` rises to the larger
/// count, `written` becomes the larger of what it has and `known` when the call gives it (the keys of its prefix the
/// log holds; `written` of the call then adds nothing), else it rises by what the call newly wrote (at most
/// [`MAX_COUNT`]), `last_seq` rises, a note is kept only
/// when the header has none (the first non-empty note wins), and nothing else changes. Returns whether the header
/// changed (then it needs a new `rev`) and what became of the call's note. `rev` is the caller's to set.
pub fn merge(h: &mut Header, b: &NewBatch) -> (bool, NoteOutcome) {
    let before = (h.commands, h.written, h.last_seq, h.note.is_some());
    h.commands = h.commands.max(b.commands);
    h.written = match b.known {
        // An absolute count: what two overlapping calls of one batch both saw is counted once.
        Some(k) => h.written.max(k),
        None => h.written.saturating_add(b.written),
    }
    .min(MAX_COUNT);
    // The parts of one import share a prefix and each says how many commands it has: written never passes commands.
    h.commands = h.commands.max(h.written);
    h.last_seq = h.last_seq.max(b.last_seq);
    let note = match (&h.note, &b.note) {
        (_, None) => NoteOutcome::None,
        (Some(_), Some(_)) => NoteOutcome::KeptEarlier,
        (None, Some(n)) => {
            h.note = Some(n.clone());
            NoteOutcome::Kept
        }
    };
    (
        before != (h.commands, h.written, h.last_seq, h.note.is_some()),
        note,
    )
}

/// A header made by the first call of its batch, with the number and `rev` the store took.
pub fn new_header(n: u32, rev: u64, b: &NewBatch) -> Header {
    Header {
        n,
        rev,
        actor: b.actor.clone(),
        key_prefix: b.key_prefix.clone(),
        tool: b.tool.clone(),
        commands: b.commands,
        written: b.known.unwrap_or(b.written),
        atomic: b.atomic,
        first_seq: b.first_seq,
        last_seq: b.last_seq,
        at_ms: b.at_ms,
        note: b.note.clone(),
        review: Review::Unreviewed,
        reviewed_by: None,
        reviewed_at_ms: None,
    }
}
