//! The words of the manage view's forms: what a name that cannot be sent says, the warning for one that exists, the line under a form, and the
//! summary of a collection.
//!
//! Whether a name can be sent, what it is compared with and the limits are the app layer's (`ManageState::drafts`, `limits`): they arrive as
//! codes and numbers, and this words them.

use meldframe_app_model::{
    CollectionRow, ManageLimits, NameDraft, NameError, NameWarning, VariableEntity, VariablesPanel,
};
use meldframe_ui_rune::words::plural;

/// The rule of the name of a variable or a collection, as the field and the refusal both say it.
pub const NAME_RULE_WORDS: &str = "Use lowercase letters, digits and single hyphens, with / between the parts, such as color/brand-500.";

/// What a name is of, in a sentence.
pub fn entity_word(e: VariableEntity) -> &'static str {
    match e {
        VariableEntity::Collection => "collection",
        VariableEntity::Mode => "mode",
        VariableEntity::Variable => "variable",
    }
}

/// The words of a name the app layer says cannot be sent.
pub fn name_error(kind: VariableEntity, error: NameError, limits: &ManageLimits) -> String {
    match error {
        NameError::Empty => format!("Give the {} a name.", entity_word(kind)),
        NameError::Hidden => {
            "A name cannot hold control, direction or invisible characters.".to_owned()
        }
        NameError::TooLong => format!(
            "Use {} characters or fewer.",
            if kind == VariableEntity::Mode {
                limits.mode_name_max
            } else {
                limits.name_max
            }
        ),
        NameError::NotPath => NAME_RULE_WORDS.to_owned(),
        NameError::Duplicate => "A variable in this collection already has this name.".to_owned(),
    }
}

/// The words of a name the core takes but the person probably did not mean.
pub fn name_warning(kind: VariableEntity, warning: NameWarning) -> String {
    let place = if kind == VariableEntity::Mode {
        "in this collection"
    } else {
        "in this file"
    };
    match warning {
        NameWarning::Same => format!(
            "A {} with this name already exists {place}. Both are kept, so tell them apart.",
            entity_word(kind)
        ),
    }
}

/// The tone of a line under a field.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Tone {
    Error,
    Warning,
    Hint,
}

/// A line under a field: what it says and in which tone.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Note {
    pub tone: Tone,
    pub text: String,
}

/// What the line under a form that adds something says about its text: a refusal only once something was typed, else a warning, else the
/// rule of the name (none for a mode, whose name is free text).
pub fn add_note(kind: VariableEntity, draft: &NameDraft, limits: &ManageLimits) -> Option<Note> {
    let check = &draft.check;
    if !draft.text.trim().is_empty()
        && let Some(e) = check.error
    {
        return Some(Note {
            tone: Tone::Error,
            text: name_error(kind, e, limits),
        });
    }
    if let Some(w) = check.warning {
        return Some(Note {
            tone: Tone::Warning,
            text: name_warning(kind, w),
        });
    }
    (kind != VariableEntity::Mode).then(|| Note {
        tone: Tone::Hint,
        text: NAME_RULE_WORDS.to_owned(),
    })
}

/// What the header of a collection says: its variables, the uses of the ones listed (a lower bound when a search or the cap leaves some
/// out), and its modes.
pub fn summary(c: &CollectionRow, p: &VariablesPanel) -> String {
    let uses: usize = c.variables.iter().map(|v| v.used_by).sum();
    let complete = p.query.trim().is_empty() && c.variables.len() == c.matched;
    format!(
        "{} \u{b7} {}{} \u{b7} {}",
        plural(c.matched, "variable", "variables"),
        if complete { "" } else { "at least " },
        plural(uses, "use", "uses"),
        plural(c.modes.len(), "mode", "modes"),
    )
}
