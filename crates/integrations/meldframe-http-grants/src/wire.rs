//! What the routes read and write: the cap a person picks, and a grant as the screen shows it.
//!
//! A grant is shown with its id, the actor of its agent, the label (made safe where the grant was made), its state, the
//! tiers of its cap, its times in milliseconds, and where the revoke at the identity provider stands. The client id is
//! not shown: the label is what a person reads, and the id (up to 2,048 bytes) is for the provider's revoke only.

use crate::fail::Fail;
use meldframe_identity::{Grant, TierCap};
use meldframe_module::RiskTier;
use meldframe_principal::Tiers;
use serde::Deserialize;
use serde_json::{Value, json};

/// The most bytes of any request body here: a cap is at most `{"cap":["read","change","delete"]}`.
pub(crate) const MAX_BODY: usize = 256;

/// The most grants one list answers: the live ones first (a person has at most 20), then the newest revoked ones.
pub(crate) const MAX_LISTED: usize = 100;

/// A grant as the screen shows it.
pub(crate) fn view(g: &Grant) -> Value {
    json!({
        "id": g.id.as_str(),
        "actor": g.actor(),
        "label": g.label,
        "state": g.state.as_str(),
        "cap": g.cap.tiers().into_iter().map(RiskTier::as_str).collect::<Vec<_>>(),
        "createdAt": g.created_ms,
        "lastUsedAt": g.last_used_ms,
        "revokedAt": g.revoked_ms,
        "revokeReason": g.revoke_reason.map(|r| r.as_str()),
        "idpRevoke": g.idp_revoke.as_str(),
        "confirmedAt": g.confirmed_ms,
        "idpAttempts": g.attempts,
        "idpNextAttemptAt": g.next_attempt_ms,
    })
}

/// The grants to list: live first, then revoked, each newest first, at most [`MAX_LISTED`].
pub(crate) fn listing(mut grants: Vec<Grant>) -> Vec<Grant> {
    grants.sort_by(|a, b| {
        let live = |g: &Grant| g.state.is_live();
        live(b)
            .cmp(&live(a))
            .then(b.created_ms.cmp(&a.created_ms))
            .then(b.id.cmp(&a.id))
    });
    grants.truncate(MAX_LISTED);
    grants
}

/// What a person may give: every tier the person's own credential holds, and nothing more.
pub(crate) fn cap_allowed(held: Tiers, cap: TierCap) -> bool {
    cap.tiers().into_iter().all(|t| held.contains(t))
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Body {
    cap: Option<Vec<String>>,
}

fn tier(word: &str) -> Option<RiskTier> {
    RiskTier::ALL.into_iter().find(|t| t.as_str() == word)
}

/// The cap a body asks for. No body, `{}` and `{"cap": null}` are Read only, which is what a grant gets unless the person
/// picks more. A list names one to three tiers, each once, by their words (`read`, `change`, `delete`); an empty list, an
/// unknown word, a repeated one, another member and a body that is not an object are refused, because a cap decides what
/// an agent may do and a guess about what the person meant is not safe.
pub(crate) fn parse_cap(bytes: &[u8]) -> Result<TierCap, Fail> {
    const FORM: &str = "the body is empty, or a JSON object {\"cap\": [\"read\", \"change\", \"delete\"]} naming each tier once";
    if bytes.iter().all(u8::is_ascii_whitespace) {
        return Ok(TierCap::read_only());
    }
    let body: Body = serde_json::from_slice(bytes).map_err(|_| Fail::bad_request(FORM))?;
    let Some(words) = body.cap else {
        return Ok(TierCap::read_only());
    };
    let mut tiers = Vec::with_capacity(words.len());
    for word in &words {
        match tier(word) {
            Some(t) if !tiers.contains(&t) => tiers.push(t),
            _ => return Err(Fail::bad_request(FORM)),
        }
    }
    if tiers.is_empty() {
        return Err(Fail::bad_request(FORM));
    }
    Ok(TierCap::of(&tiers))
}

/// A body for a route that takes none (deny, revoke): empty, or an empty object, and nothing else.
pub(crate) fn expect_empty(bytes: &[u8]) -> Result<(), Fail> {
    const FORM: &str = "this call takes no body";
    if bytes.iter().all(u8::is_ascii_whitespace) {
        return Ok(());
    }
    match serde_json::from_slice::<serde_json::Map<String, Value>>(bytes) {
        Ok(m) if m.is_empty() => Ok(()),
        _ => Err(Fail::bad_request(FORM)),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn cap(text: &str) -> Result<Vec<&'static str>, ()> {
        parse_cap(text.as_bytes())
            .map(|c| c.tiers().into_iter().map(RiskTier::as_str).collect())
            .map_err(|_| ())
    }

    #[test]
    fn no_choice_is_read_only_and_a_choice_is_what_was_named() {
        for none in ["", "  ", "{}", r#"{"cap":null}"#] {
            assert_eq!(cap(none), Ok(vec!["read"]), "{none:?}");
        }
        assert_eq!(cap(r#"{"cap":["change"]}"#), Ok(vec!["change"]));
        assert_eq!(
            cap(r#"{"cap":["delete","read","change"]}"#),
            Ok(vec!["read", "change", "delete"])
        );
    }

    #[test]
    fn a_body_that_is_not_exactly_a_cap_is_refused() {
        let wrong = [
            r#"{"cap":[]}"#,
            r#"{"cap":["read","read"]}"#,
            r#"{"cap":["Read"]}"#,
            r#"{"cap":["admin"]}"#,
            r#"{"cap":["read","change","delete","read"]}"#,
            r#"{"cap":"read"}"#,
            r#"{"cap":["read"],"person":"per_x"}"#,
            r#"["read"]"#,
            "null",
            "read",
            r#"{"cap":["read"]} {}"#,
            "{",
        ];
        for body in wrong {
            assert_eq!(cap(body), Err(()), "{body}");
        }
    }

    #[test]
    fn a_cap_above_what_the_person_holds_is_not_allowed() {
        let read_only = Tiers::of(&[RiskTier::Read]);
        assert!(cap_allowed(read_only, TierCap::read_only()));
        assert!(!cap_allowed(
            read_only,
            TierCap::of(&[RiskTier::Read, RiskTier::Change])
        ));
        assert!(!cap_allowed(read_only, TierCap::of(&[RiskTier::Delete])));
        assert!(cap_allowed(Tiers::all(), TierCap::of(&RiskTier::ALL)));
        assert!(!cap_allowed(Tiers::none(), TierCap::read_only()));
    }

    #[test]
    fn a_route_with_no_body_takes_nothing_but_nothing_or_an_empty_object() {
        for ok in ["", " ", "{}", " { } "] {
            assert!(expect_empty(ok.as_bytes()).is_ok(), "{ok:?}");
        }
        for wrong in [r#"{"cap":["read"]}"#, "[]", "null", "x", "{"] {
            assert!(expect_empty(wrong.as_bytes()).is_err(), "{wrong}");
        }
    }
}
