//! The words of the Import variables dialog: what the last import came to, the lines of its report, the help under the field, and what a
//! file that was not read says.
//!
//! What was imported or refused and why are the app layer's (`VariablesIo::import`: a status, a code and the counts); this words them. The
//! limits arrive as numbers (`max_variables` of the result, `ManageLimits`), and every text of the report was made safe to show where it
//! entered the app layer (rule U9), so a row is drawn as it came.

use crate::manage_words::entity_word;
use meldframe_app_model::{ImportEntry, ImportStatus, ManageLimits, VariablesImportResult};
use meldframe_ui_rune::words::{name_of, plural, size_text};
use std::collections::HashMap;

/// The most bytes of a file the dialog reads into its field. This protects the window and is not the import limit, which is the app
/// layer's (`VariablesImportResult::limit`): a text over that is refused there, with both sizes.
pub const READ_CAP: usize = 1024 * 1024;

/// How the result of an import is drawn.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ResultTone {
    Ok,
    Neutral,
    Error,
}

/// The result of the last import, worded: the tone picks the colours, the lines are the sentences under the title.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ImportWords {
    pub tone: ResultTone,
    pub title: &'static str,
    pub lines: Vec<String>,
}

/// What the dialog says of `r`.
pub fn import_words(r: &VariablesImportResult, limits: &ManageLimits) -> ImportWords {
    let rep = r.report.as_ref();
    match r.status {
        ImportStatus::Imported => {
            // A report is there whenever the text was read; if it is not, the counts are not known and are not drawn as zero.
            let mut lines = vec![match rep {
                None => "The variables were added. The counts of what was added are not known."
                    .to_owned(),
                Some(p) => format!(
                    "{}, {} and {} were added: {} and {}, {} among them.",
                    plural(p.collections, "collection", "collections"),
                    plural(p.modes, "mode", "modes"),
                    plural(p.variables, "variable", "variables"),
                    plural(p.colors, "colour", "colours"),
                    plural(p.numbers, "number", "numbers"),
                    plural(p.aliases, "alias", "aliases"),
                ),
            }];
            if let Some(p) = rep.filter(|p| p.skipped > 0) {
                lines.push(format!(
                    "{} {} left out, and the report below says why.",
                    plural(p.skipped, "custom property", "custom properties"),
                    if p.skipped == 1 { "was" } else { "were" }
                ));
            }
            lines.push("One undo takes the whole import back.".to_owned());
            ImportWords {
                tone: ResultTone::Ok,
                title: "Imported",
                lines,
            }
        }
        ImportStatus::Nothing => {
            let mut lines = vec![
                "No variable was found in this text that the file can hold, so nothing was added."
                    .to_owned(),
            ];
            if rep.is_some_and(|p| !p.entries.is_empty()) {
                lines.push("The report below says what was skipped.".to_owned());
            }
            ImportWords {
                tone: ResultTone::Neutral,
                title: "Nothing to import",
                lines,
            }
        }
        ImportStatus::Refused => ImportWords {
            tone: ResultTone::Error,
            title: "Nothing was imported",
            lines: vec![refusal(r, limits)],
        },
    }
}

fn refusal(r: &VariablesImportResult, limits: &ManageLimits) -> String {
    match r.code.as_deref().unwrap_or("") {
        "empty_text" => "There is no text to import. Paste CSS into the field or choose a file.".to_owned(),
        "E_IMPORT_TOO_LARGE" => format!(
            "This text is {} and an import reads at most {}. Send the style sheet in parts.",
            size_text(Some(r.bytes)),
            size_text(Some(r.limit))
        ),
        "E_DUPLICATE_ID" | "E_DUPLICATE_NAME" => {
            let what = match &r.at {
                Some(at) => format!("The {} {}", entity_word(at.entity), name_of(&at.name)),
                None => "Something in this text".to_owned(),
            };
            format!(
                "{what} is already in this file. An import only adds: it does not change what the file holds, and a second import of the same names is refused. Edit the existing variables in Manage variables."
            )
        }
        // The count of the report stops at the 5,000 of a file, so the text is only said to be over the cap.
        "E_IMPORT_TOO_MANY" => format!(
            "This text has more than {} and the dialog imports at most {} at a time, so that every change reaches the server. Split the text, or ask your agent to import it with the tool import_tokens, which reads the same CSS in parts.",
            plural(r.max_variables, "variable", "variables"),
            r.max_variables
        ),
        "E_TOO_MANY_ENTRIES" => format!(
            "Adding this would go over a limit of the file: at most {}, {} in a collection and {}. Remove some first, or import less.",
            plural(limits.collections, "collection", "collections"),
            plural(limits.modes, "mode", "modes"),
            plural(limits.variables, "variable", "variables")
        ),
        "outbox_full" => "Too many changes are waiting for the server, so nothing was changed. Wait until it catches up, then try again.".to_owned(),
        code => format!("The change was not made ({code})."),
    }
}

/// One line of the report with the identity that makes its key: the code and the name, and a count for a second line that is the same.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct EntryRow<'a> {
    pub identity: String,
    pub entry: &'a ImportEntry,
}

/// The lines of the report, each with its identity (`converted:--c@root`, `converted~2:--c@root` for an identical second one).
pub fn entry_rows(list: &[ImportEntry]) -> Vec<EntryRow<'_>> {
    let mut seen: HashMap<(&str, &str), usize> = HashMap::new();
    list.iter()
        .map(|e| {
            let n = seen.entry((e.code.as_str(), e.name.as_str())).or_insert(0);
            *n += 1;
            let identity = if *n == 1 {
                format!("{}:{}", e.code, e.name)
            } else {
                format!("{}~{n}:{}", e.code, e.name)
            };
            EntryRow { identity, entry: e }
        })
        .collect()
}

/// The count line under the report when it was cut at its cap.
pub fn omitted_text(n: usize) -> Option<String> {
    (n > 0).then(|| format!("{} not listed.", plural(n, "more line", "more lines")))
}

/// What the person is told when the file chosen is too large for the dialog to read.
pub fn file_problem(bytes: usize) -> Option<String> {
    (bytes > READ_CAP).then(|| {
        format!(
            "This file is {}. A style sheet of more than {} is not read here: send it in parts.",
            size_text(Some(bytes)),
            size_text(Some(READ_CAP))
        )
    })
}

/// What the person is told about a file that was read: its name as the app layer made it safe, and its size.
pub fn file_read_note(name: &str, bytes: usize) -> String {
    format!(
        "Read {} ({}). Check it, then import.",
        name_of(name),
        size_text(Some(bytes))
    )
}

/// The help under the import field: what is read, what is not run, what the names become.
pub fn import_help(max_variables: usize) -> [String; 3] {
    [
        "Reads the custom properties of :root, of a dark rule (.dark, [data-theme=dark] or a prefers-color-scheme: dark query) and of a Tailwind v4 @theme block. Nothing in the text is run or fetched, and the file does not leave your computer.".to_owned(),
        format!(
            "At most {max_variables} variables at a time: for a longer style sheet, ask your agent to use the tool import_tokens, which reads the same CSS in parts."
        ),
        "The import only adds, and one undo takes it all back. The names are read as written (--brand-500 is the variable brand-500), in a collection made for the block it came from.".to_owned(),
    ]
}
