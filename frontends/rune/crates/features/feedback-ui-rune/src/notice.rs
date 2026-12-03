//! What a refusal says to the person, in the toast: the words of a code, and the one line for the events of a dispatch.
//!
//! The words are the web copy's (`packages/web-document/src/notices.ts`), copied until E8.6, with `app` where the web says page. Pure,
//! and no rule of the product: whether something was refused is the app layer's (`Event::Refused`, `Event::OpRejected`), and the
//! code was made safe where it entered the app layer (rule U9).

use meldframe_app_model::Event;

/// The rule of the name of a variable or a collection, as the field and the refusal both say it.
const NAME_RULE: &str = "Use lowercase letters, digits and single hyphens, with / between the parts, such as color/brand-500.";

/// The codes the server sends, and those of the file's own checks that reach a person through it (`E_` codes), with their words.
const SERVER: &[(&str, &str)] = &[
    ("forbidden", "This change is not allowed."),
    (
        "approval_required",
        "This delete needs the owner's approval and was not done.",
    ),
    (
        "approval_denied",
        "The owner said no. The change was not made.",
    ),
    (
        "approval_expired",
        "The approval ran out. The change was not made.",
    ),
    (
        "approval_limit",
        "Too many approvals are open. Try again later.",
    ),
    (
        "conflict",
        "Someone changed this node first. Look at its current state and try again.",
    ),
    ("not_found", "That node no longer exists."),
    ("stale_client", "This app is out of date. Reload it."),
    (
        "quota_storage",
        "The workspace storage is full. Your files are unchanged; edits that add data are paused until space is freed.",
    ),
    ("rate_limited", "Too fast: wait a moment and try again."),
    (
        "unavailable",
        "The server could not be reached, so the change was not made. Try again in a moment.",
    ),
    (
        "outbox_full",
        "Too many changes are waiting for the server, so nothing was changed. Wait until it catches up, then try again.",
    ),
    ("E_INVALID_NAME", NAME_RULE),
    (
        "E_DUPLICATE_NAME",
        "A variable in this collection already has that name.",
    ),
    (
        "E_TOO_LONG",
        "That text is longer than this field allows. Shorten it.",
    ),
    (
        "E_TOO_MANY_ENTRIES",
        "That would go over a limit: there are already as many as the file allows. Remove one first.",
    ),
    (
        "E_DEFAULT_MODE",
        "The first mode is the default one and stays. Remove another mode.",
    ),
    (
        "E_VARIABLE_IN_USE",
        "Something still uses this variable, so it was not removed. Remove it again and choose Detach to turn each use into its value.",
    ),
    (
        "E_COLLECTION_NOT_EMPTY",
        "This collection still has variables, so it was not removed. Remove it again and choose Detach to remove them with it.",
    ),
    ("E_VARIABLE_NOT_FOUND", "That variable no longer exists."),
    ("E_MODE_NOT_FOUND", "That mode no longer exists."),
    (
        "E_COLLECTION_NOT_FOUND",
        "That collection no longer exists.",
    ),
    (
        "E_INCOMPLETE_VALUES",
        "The modes of this collection changed at the same moment, so the variable was not added. Try again.",
    ),
    (
        "E_INVALID_MODES",
        "That mode could not be added to this collection.",
    ),
    (
        "E_DUPLICATE_ID",
        "Something with the same id exists already. Try again.",
    ),
];

/// The refusals the app layer makes itself, before anything is sent.
const LOCAL: &[(&str, &str)] = &[
    ("invalid_value", "That is not a valid value for this field."),
    ("not_bindable", "That field cannot take a variable here."),
    ("invalid", "That value is not allowed here."),
    ("limit", "That is the most there can be."),
    ("min_stops", "A gradient keeps at least two stops."),
    ("no_gradient", "This node has no gradient."),
    (
        "part_not_found",
        "That shadow or gradient stop is not there any more.",
    ),
    ("name_empty", "Give it a name."),
    (
        "name_hidden",
        "A name cannot hold control, direction or invisible characters.",
    ),
    ("no_image", "This node has no image to show."),
    (
        "gradient_on_text",
        "Text is painted with a colour: put the gradient on a frame or a shape behind it.",
    ),
    ("not_selected", "Select that node first."),
    ("E_INVALID_COLOR", "That is not a colour. Use a hex colour."),
    ("E_NOT_FINITE", "That number is not valid."),
    ("E_OUT_OF_RANGE", "That number is out of range."),
    (
        "E_TYPE_MISMATCH",
        "That variable has the wrong type for this field.",
    ),
    ("E_ALIAS_CYCLE", "An alias cannot lead back to itself."),
    ("E_ALIAS_TOO_DEEP", "That chain of aliases is too long."),
];

fn find(table: &[(&str, &'static str)], code: &str) -> Option<&'static str> {
    table.iter().find(|(c, _)| *c == code).map(|(_, w)| *w)
}

/// Every code that has words of its own, in either table, so that a test can read them all.
#[doc(hidden)]
pub fn codes() -> impl Iterator<Item = &'static str> {
    SERVER.iter().chain(LOCAL).map(|(c, _)| *c)
}

/// The message for one event: a refusal of the app (the server's words, then its own, then the code), a rejection of an op (the server's
/// words, then the code), and nothing for any other event. A rejection with `retryable` set is said too: the app only raises one when
/// its retries ran out, and the view went back. The web copy says nothing then, so the edit is gone with no word; this one does not.
pub fn notice_for(e: &Event) -> Option<String> {
    match e {
        Event::Refused { code } => Some(
            find(SERVER, code)
                .or_else(|| find(LOCAL, code))
                .map_or_else(
                    || format!("The change was not made ({code})."),
                    str::to_owned,
                ),
        ),
        Event::OpRejected { code, .. } => Some(find(SERVER, code).map_or_else(
            || format!("The server refused the change ({code})."),
            str::to_owned,
        )),
        _ => None,
    }
}

/// The message for the last refusal among the events of one dispatch, or none.
pub fn notice_from_events(events: &[Event]) -> Option<String> {
    events.iter().rev().find_map(notice_for)
}

/// What is said once of an image that could not be loaded (`LoadedAssets::problems` of the canvas gives the code, made safe there):
/// the box draws its fill meanwhile.
pub fn image_problem(code: &str) -> String {
    format!("An image could not be loaded ({code}).")
}
