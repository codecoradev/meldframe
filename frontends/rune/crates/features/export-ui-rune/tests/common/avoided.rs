//! The words of `GLOSSARY.md`'s `_Avoid_` lines that could come up in the Export section and dialog. The check itself is the kit's
//! (`meldframe_ui_rune::gallery::words`).

/// Workspace (team, organization, account), File (document, board), Frame (artboard, screen), Node (layer, element, object), Variable
/// (token, style, theme value), Mode (theme, skin), Export (build, publish), Capture (screenshot, render), Fidelity (accuracy, parity),
/// Actor (user, author), Agent (bot, assistant), Review (approval, staging), Checkpoint (snapshot), Shell (wrapper, container, runtime),
/// Front end (frontend, GUI), Op (operation, request, transaction, changeset, mutation, action), Note (comment, annotation, remark,
/// metadata), Lane and Run (session, swimlane), Room (channel), Approval (permission) and the persistent message (notification).
///
/// Not here, and why: `save`, which the glossary avoids for a Checkpoint only and which is the word of the dialog's button and of
/// the line that says a file was saved (the Export dialog saves a file, it does not make a checkpoint); `style` and `theme`, which the
/// glossary avoids for a Variable and a Mode and which are the words of this dialog for how its CSS is written (the Style control,
/// as the web copy words it) and for nothing else; `render` and `build` (everyday verbs the plan and the report do not use); and
/// `layer`, `element`, `object` and `screen`, which are everyday words that the texts do not need (the hidden words of the
/// report are the export's own sentences, which `tests/hostile.rs` draws and which hold node names and codes).
pub const AVOIDED: [&str; 31] = [
    "account",
    "team",
    "organization",
    "document",
    "board",
    "artboard",
    "user",
    "author",
    "session",
    "approval",
    "snapshot",
    "operation",
    "mutation",
    "request",
    "transaction",
    "changeset",
    "metadata",
    "comment",
    "annotation",
    "remark",
    "bot",
    "assistant",
    "swimlane",
    "channel",
    "staging",
    "action",
    "permission",
    "notification",
    "screenshot",
    "frontend",
    "wrapper",
];

/// Fail on the first avoided word that `words` holds (the matching is the kit's).
#[track_caller]
pub fn assert_none_avoided<'a>(words: impl IntoIterator<Item = &'a str>) {
    meldframe_ui_rune::gallery::words::assert_none_avoided(&AVOIDED, words);
}
