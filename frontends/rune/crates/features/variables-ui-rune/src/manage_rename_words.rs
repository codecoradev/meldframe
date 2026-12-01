//! The words of a rename and of the question before a removal: what the field says about the export, what changed under it, and what each
//! answer of the question does.
//!
//! Which text is no change, what a rename is checked against, what a removal touches and the numbers of it are the app layer's
//! (`ManageState::rename`, `removal`): they arrive as data and this words them.

use crate::manage_words::{NAME_RULE_WORDS, Note, Tone, name_error, name_warning};
use meldframe_app_model::{ManageLimits, ManageTarget, Removal, RenameField, VariableEntity};
use meldframe_ui_rune::words::{name_of, plural};

const ALIASES: &str = "Bindings and aliases keep working.";

/// What a rename does to the export, for what is true of the kind: a variable is `--<collection>-<name>`, a collection is in that name and in
/// the attribute of its modes, and a mode is exported only from the second on (the first is the `:root` rule).
pub fn rename_hint(kind: VariableEntity, first: bool) -> String {
    if kind != VariableEntity::Mode {
        return format!(
            "The next export uses the new name. Code that uses the old name has to change. {ALIASES}"
        );
    }
    if first {
        format!(
            "The first mode is the default one; its name is not part of the exported names. {ALIASES}"
        )
    } else {
        format!("The next export uses the new name for this mode. {ALIASES}")
    }
}

/// What the line under the field of a rename says: a refusal of the text (not for text that is no change), a warning, or what the rename does.
pub fn rename_note(kind: VariableEntity, f: &RenameField, limits: &ManageLimits) -> Note {
    if !f.unchanged
        && let Some(e) = f.check.error
    {
        return Note {
            tone: Tone::Error,
            text: name_error(kind, e, limits),
        };
    }
    if let Some(w) = f.check.warning {
        return Note {
            tone: Tone::Warning,
            text: name_warning(kind, w),
        };
    }
    let text = if kind == VariableEntity::Mode {
        rename_hint(kind, f.first)
    } else {
        format!("{NAME_RULE_WORDS} {}", rename_hint(kind, f.first))
    };
    Note {
        tone: Tone::Hint,
        text,
    }
}

/// What the field says when the name changed under it (another actor's rename), none while it is the one the field opened with.
pub fn moved_words(opened: &str, current: &str) -> Option<String> {
    (opened != current).then(|| {
        format!(
            "This name changed to \u{201c}{}\u{201d} while you were editing.",
            name_of(current)
        )
    })
}

/// What a removal's question says and the button that goes ahead.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RemovalWords {
    pub text: String,
    /// `Detach` when something is let go first, `Remove` when nothing is.
    pub confirm: &'static str,
}

/// The words of the question before a removal, for what the app layer says it touches.
pub fn removal_words(r: &Removal) -> RemovalWords {
    let name = format!("\u{201c}{}\u{201d}", name_of(&r.name));
    match &r.target {
        ManageTarget::Mode { .. } => RemovalWords {
            text: format!(
                "Remove the mode {name}? Its values go; the other modes keep theirs. Undo brings it back."
            ),
            confirm: "Remove",
        },
        ManageTarget::Variable { .. } if !r.detach => RemovalWords {
            text: format!("Remove {name}? Nothing uses it. Undo brings it back."),
            confirm: "Remove",
        },
        ManageTarget::Variable { .. } => RemovalWords {
            text: format!(
                "{name} has {} (node fields and aliases). Detach turns each use into a plain value (a node takes the value of the default mode), then removes the variable. One undo puts it all back.",
                plural(r.uses, "use", "uses")
            ),
            confirm: "Detach",
        },
        ManageTarget::Collection { .. } if !r.detach => RemovalWords {
            text: format!("Remove the empty collection {name}? Undo brings it back."),
            confirm: "Remove",
        },
        ManageTarget::Collection { .. } => {
            let used = if r.uses == 0 {
                "Nothing uses them.".to_owned()
            } else {
                format!(
                    "There {} {} in the file (node fields and aliases; aliases among these variables count too).",
                    if r.uses == 1 { "is" } else { "are" },
                    plural(r.uses, "use", "uses")
                )
            };
            RemovalWords {
                text: format!(
                    "Remove the collection {name} with {}? {used} Detach turns every use into a plain value, then removes the variables and the collection. One undo puts it all back.",
                    plural(r.variables, "variable", "variables")
                ),
                confirm: "Detach",
            }
        }
    }
}
