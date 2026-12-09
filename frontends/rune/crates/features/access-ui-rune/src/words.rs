//! The words of the access screens that the app layer does not hold: what a refusal says, where a grant stands, what kind of change an
//! approval is for and a time as a person reads it.
//!
//! The tier lines of a row (`TierLine::text`) and the order of the rows are the app layer's (`meldframe-app-access`); the server sends a
//! stable code and a sentence for a developer (`docs/error-codes.md`), and only the code is read here, so every word on the screen is
//! this file's and a code it has no words for gets the general sentence. Each sentence says what happened to the change, as the error
//! pages of the editor do.

use meldframe_app::{GrantRow, GrantStatus, IdpRevoke, RevokeReason};

/// The sentence for a code that has no words of its own.
pub const GENERAL: &str = "That did not work. Nothing was changed. Try again.";

/// The words for the codes of the server's access routes (`docs/error-codes.md`) and of the app layer's own refusals
/// (`meldframe-app-access`: `not_signed_in`, `not_found`, `busy`, `not_allowed` and `expired`; `invalid_id` and `invalid` are the
/// general sentence).
pub const WORDS: &[(&str, &str)] = &[
    (
        "person_required",
        "Only a signed-in person decides this. Nothing was changed.",
    ),
    (
        "person_disabled",
        "You were disabled on this server, so you cannot decide this. Ask the owner.",
    ),
    (
        "origin_not_allowed",
        "That did not come from this page. Nothing was changed. Reload the page and try again.",
    ),
    (
        "grant_not_found",
        "That agent is no longer listed. Nothing was changed.",
    ),
    (
        "grant_wrong_state",
        "That agent changed since you looked. Nothing was changed.",
    ),
    (
        "revoke_not_retryable",
        "Nothing is left to tell the sign-in provider. Nothing was changed.",
    ),
    (
        "cap_not_allowed",
        "You cannot give an agent more than you hold yourself. Nothing was changed.",
    ),
    (
        "grant_limit",
        "Too many agents are listed. Revoke one you no longer use, then try again.",
    ),
    (
        "approval_not_found",
        "That approval is gone. Nothing was changed.",
    ),
    (
        "approval_not_pending",
        "That approval was answered or ran out before you did. Nothing was changed.",
    ),
    (
        "approval_own_request",
        "You cannot answer an approval that was asked in your own name. Ask another person.",
    ),
    (
        "rate_limited",
        "Too many tries. Nothing was changed. Wait a moment and try again.",
    ),
    (
        "request_timeout",
        "It took too long to arrive. Nothing was changed. Try again.",
    ),
    (
        "unavailable",
        "The server could not do that right now. Nothing was changed. Try again in a moment.",
    ),
    (
        "not_signed_in",
        "You are signed out. Nothing was changed. Sign in again.",
    ),
    (
        "not_found",
        "That is no longer listed. Nothing was changed.",
    ),
    (
        "busy",
        "Wait for the last answer first. Nothing was changed.",
    ),
    (
        "not_allowed",
        "That is not possible for this row any more. Nothing was changed.",
    ),
    ("expired", "That approval ran out. Nothing was changed."),
];

/// The words for a code: its own, or the general sentence for a code this file has none for (a text that only looks like a code, too).
pub fn refusal_words(code: &str) -> &'static str {
    WORDS
        .iter()
        .find(|(c, _)| *c == code)
        .map_or(GENERAL, |(_, words)| *words)
}

/// What the screen says when a list could not be read.
pub const LOAD_FAILED: &str =
    "The list could not be loaded. It is asked for again every few seconds.";

/// Where a grant stands, in words, and never only a colour.
pub fn status_words(row: &GrantRow) -> String {
    match row.status {
        GrantStatus::Pending => "Waiting for you".to_owned(),
        GrantStatus::Active => "Allowed".to_owned(),
        GrantStatus::Revoked => {
            let reason = row.revoke.map(|r| r.reason);
            let how = match reason {
                Some(RevokeReason::Denied) => "Denied.",
                Some(RevokeReason::PersonDisabled) => "Ended: the person was disabled.",
                _ => "Revoked.",
            };
            match row.revoke.map(|r| r.idp) {
                Some(IdpRevoke::Queued) => {
                    format!("{how} The sign-in provider is still being told.")
                }
                Some(IdpRevoke::Failed) => {
                    format!("{how} The sign-in provider could not be told; try again.")
                }
                _ => how.to_owned(),
            }
        }
    }
}

/// The kind of change an approval is for: the server's stable word, spelled for a person. A kind this file has no words for is shown as
/// the server said it with its underscores as spaces (the app layer made it a short, safe word).
pub fn kind_words(kind: &str) -> String {
    match kind {
        "remove_node" => "Delete".to_owned(),
        other => other.replace('_', " "),
    }
}

/// A time of the server, which counts milliseconds, as a person reads it: the date and the time to the minute in the zone
/// `utc_offset_min` minutes east of UTC, which the sentence names (`UTC`, `UTC+01:00`).
pub fn when(ms: u64, utc_offset_min: i32) -> String {
    let minutes = i64::try_from(ms / 60_000).unwrap_or(0) + i64::from(utc_offset_min);
    let (days, minute_of_day) = (minutes.div_euclid(1440), minutes.rem_euclid(1440));
    let (y, m, d) = civil(days);
    let zone = match utc_offset_min {
        0 => "UTC".to_owned(),
        n => format!(
            "UTC{}{:02}:{:02}",
            if n < 0 { '-' } else { '+' },
            n.abs() / 60,
            n.abs() % 60
        ),
    };
    format!(
        "{y:04}-{m:02}-{d:02} {:02}:{:02} {zone}",
        minute_of_day / 60,
        minute_of_day % 60
    )
}

/// The calendar date of a day count from 1970-01-01 (Howard Hinnant's `civil_from_days`).
fn civil(days: i64) -> (i64, i64, i64) {
    let z = days + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z.rem_euclid(146_097);
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    (yoe + era * 400 + i64::from(m <= 2), m, d)
}
