//! The words of the panel: the labels of the types and of the fields a variable binds to, what a value field shows, and the lines that say
//! how much of the list is drawn.
//!
//! The rules behind them (what matches a search, what is listed, which field a variable fits) are the app layer's: they arrive as data
//! and this words them.

use meldframe_app_model::{BindField, CollectionRow, ModeValue, VariablesPanel};
use meldframe_protocol::VarType;
use meldframe_ui_rune::words::{name_of, plural};

/// The word for a type: the heading above its rows.
pub fn type_label(kind: VarType) -> &'static str {
    match kind {
        VarType::Color => "Color",
        VarType::Number => "Number",
    }
}

/// The word on the button of a field a variable can be bound to.
pub fn field_label(field: BindField) -> &'static str {
    match field {
        BindField::Fill => "Fill",
        BindField::Radius => "Radius",
        BindField::Opacity => "Opacity",
    }
}

/// The hint under the mode switches.
pub const MODE_HINT: &str = "Switch mode to edit its values.";

/// How many variables match the search, of how many there are: `3 of 12`.
pub fn count_line(p: &VariablesPanel) -> String {
    format!("{} of {}", p.matched, p.total)
}

/// A value as its field shows it: an alias as the name of its target after an arrow.
pub fn display(v: &ModeValue) -> String {
    if v.alias.is_some() {
        format!("\u{2192} {}", v.text)
    } else {
        v.text.clone()
    }
}

/// The name of a mode for a label: the name the app layer gave, or a word for one that is nothing, or the id for a mode the collection
/// does not have.
pub fn mode_name(c: &CollectionRow, id: &str) -> String {
    c.modes
        .iter()
        .find(|m| m.id == id)
        .map_or_else(|| id.to_owned(), |m| name_of(&m.name).to_owned())
}

/// The value a row shows: the one of the mode the collection is on.
pub fn shown_value<'a>(c: &CollectionRow, values: &'a [ModeValue]) -> Option<&'a ModeValue> {
    values.iter().find(|v| v.mode == c.active)
}

/// How many variables the panel lists.
pub fn listed(p: &VariablesPanel) -> usize {
    p.collections.iter().map(|c| c.variables.len()).sum()
}

/// What the panel says in place of a list: nothing in the file, or nothing that matches.
pub fn empty_line(p: &VariablesPanel) -> Option<&'static str> {
    if p.total == 0 {
        Some("This file has no variables yet. An agent can import variables or add them.")
    } else if p.matched == 0 {
        Some("No variable matches the search.")
    } else {
        None
    }
}

/// The line under the list when the search matched more variables than the panel lists.
pub fn truncated_line(p: &VariablesPanel) -> Option<String> {
    let n = listed(p);
    (p.matched > n).then(|| {
        format!(
            "Showing {n} of {}. Narrow the search to see the rest.",
            p.matched
        )
    })
}

/// The line under a collection that matched more variables than are listed of it.
pub fn more_line(c: &CollectionRow) -> Option<String> {
    let more = c
        .matched
        .checked_sub(c.variables.len())
        .filter(|n| *n > 0)?;
    Some(format!(
        "{} in {}",
        plural(more, "more", "more"),
        name_of(&c.name)
    ))
}

/// The accessible description of a variable's row: how many fields and aliases use it.
pub fn use_words(used_by: usize) -> String {
    if used_by == 0 {
        "unused".to_owned()
    } else {
        format!("used {used_by}")
    }
}
