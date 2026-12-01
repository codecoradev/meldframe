//! The words of a rename: what the field says about the export and what changed under it.
//!
//! Which text is no change and what a rename is checked against are the app layer's (`ManageState::rename`): they arrive as data and
//! this words them.

use crate::manage_words::{NAME_RULE_WORDS, Note, Tone, name_error, name_warning};
use meldframe_app_model::{ManageLimits, RenameField, VariableEntity};
use meldframe_ui_rune::words::name_of;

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
