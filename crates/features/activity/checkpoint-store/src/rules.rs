//! The rules every adapter of the checkpoint store applies: the key, and the plan of a create.

use super::CheckpointError;
use meldframe_activity::checkpoints::{Checkpoint, Kind, NewCheckpoint, Rolled, roll};
use meldframe_activity::is_hidden_text;

/// The longest key of a request, in bytes (the limit of an op key).
pub const MAX_KEY: usize = 100;

/// A key: not empty, at most [`MAX_KEY`] bytes, no control or hidden character.
pub fn check_key(key: &str) -> Result<(), CheckpointError> {
    if key.is_empty() || key.len() > MAX_KEY {
        return Err(CheckpointError::Invalid(format!(
            "the key is empty or over {MAX_KEY} bytes"
        )));
    }
    match key.chars().find(|c| is_hidden_text(*c)) {
        Some(c) => Err(CheckpointError::Invalid(format!(
            "the key holds a control or hidden character (U+{:04X})",
            c as u32
        ))),
        None => Ok(()),
    }
}

/// A row of a file with the key it was made with, as an adapter holds it.
#[derive(Debug, Clone, Copy)]
pub struct Held<'a> {
    pub row: &'a Checkpoint,
    pub key: Option<&'a str>,
}

/// What a create comes to.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Plan {
    /// The request was made before: this row answers it and nothing is written.
    Existing(u32),
    /// A new row, with the rows that roll out.
    Insert(Rolled),
}

/// The plan of a create in a file that holds `held` (all of its rows) with the counter at `next_n`, decided in this
/// order so every adapter answers alike: the key is checked (a run start has none), a key already used by this actor
/// answers its row or is `key_reused`, a run start already taken for its actor and `seq` answers its row, and
/// otherwise [`roll`] decides, with `checkpoint_full` for a `manual` row the file cannot take.
pub fn plan(
    held: &[Held<'_>],
    next_n: u32,
    key: Option<&str>,
    new: &NewCheckpoint,
) -> Result<Plan, CheckpointError> {
    match (key, new.kind()) {
        (Some(_), Kind::RunStart) => {
            return Err(CheckpointError::Invalid(
                "a run start is taken by the server and has no key".into(),
            ));
        }
        (Some(k), _) => check_key(k)?,
        (None, _) => {}
    }
    if let Some(k) = key
        && let Some(h) = held
            .iter()
            .find(|h| h.key == Some(k) && h.row.by.as_deref() == new.by())
    {
        return if same_request(h.row, new) {
            Ok(Plan::Existing(h.row.n))
        } else {
            Err(CheckpointError::KeyReused(h.row.n))
        };
    }
    if new.kind() == Kind::RunStart
        && let Some(h) = held.iter().find(|h| {
            h.row.kind == Kind::RunStart
                && h.row.about.as_deref() == new.about()
                && h.row.seq == new.seq()
        })
    {
        return Ok(Plan::Existing(h.row.n));
    }
    let rows: Vec<Checkpoint> = held.iter().map(|h| h.row.clone()).collect();
    Ok(Plan::Insert(roll(&rows, next_n, new)?))
}

/// Whether a row is what a request asks for: the kind, the `seq`, the label and the actor it is about.
fn same_request(row: &Checkpoint, new: &NewCheckpoint) -> bool {
    row.kind == new.kind()
        && row.seq == new.seq()
        && row.label.as_ref() == new.label()
        && row.about.as_deref() == new.about()
}
