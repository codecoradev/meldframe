//! The query strings of the two routes, read strictly and before anything uses a value (ADR-0022, "Bounds on every
//! input", and the notes of slice 5b).
//!
//! The pure core compares a `state` of any length and takes the first `iss` it is given, so the bounds and the
//! duplicates are this file's: a query over 4 KiB, one that does not decode, a `state` or a `code` over 512 bytes, an
//! `iss` over 512 and any of `state`, `code`, `iss` and `error` given twice are refused before the attempt is read or
//! the provider is called. A repeated parameter is refused and not resolved to its first or last value, because a proxy
//! or a framework in front of the server may resolve it the other way. Parameters of other names (a provider adds
//! `session_state` or `error_description`) are ignored.

use super::reply::LoginError;
use meldframe_identity::ReturnTo;

/// The most bytes of a query string either route reads.
pub(crate) const MAX_QUERY: usize = 4096;
/// The most bytes of `state` and of `code` (ADR-0022).
pub(crate) const MAX_STATE: usize = 512;
/// The most bytes of `iss`: the longest issuer a store keeps.
pub(crate) const MAX_ISS: usize = meldframe_identity::MAX_ISSUER;
/// The most bytes of `error`.
pub(crate) const MAX_ERROR: usize = 64;

/// What the provider put in the query of the callback.
#[derive(Default, PartialEq, Eq)]
pub(crate) struct Callback {
    pub state: Option<String>,
    pub code: Option<String>,
    pub iss: Option<String>,
    pub error: Option<String>,
}

/// A `Debug` that says which parameters are there and prints none of them: the `code` and the `state` are secrets of
/// one sign-in and must not reach a log through a stray `{:?}`.
impl std::fmt::Debug for Callback {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Callback")
            .field("state", &self.state.is_some())
            .field("code", &self.code.is_some())
            .field("iss", &self.iss.is_some())
            .field("error", &self.error.is_some())
            .finish()
    }
}

/// The pairs of a query of at most 4 KiB that decodes. The decoder replaces a byte sequence that is not UTF-8 with U+FFFD
/// instead of failing, so a value with that character is refused here: no value of these routes has one, and a text that
/// was rewritten on the way in must not be compared or stored as if the person had sent it.
fn pairs(raw: &str) -> Option<Vec<(String, String)>> {
    if raw.len() > MAX_QUERY {
        return None;
    }
    let pairs: Vec<(String, String)> = serde_urlencoded::from_str(raw).ok()?;
    let rewritten = |text: &String| text.contains('\u{FFFD}');
    (!pairs
        .iter()
        .any(|(name, value)| rewritten(name) || rewritten(value)))
    .then_some(pairs)
}

/// The callback's query, or the code to send the person back with.
pub(crate) fn callback(raw: Option<&str>) -> Result<Callback, LoginError> {
    let mut out = Callback::default();
    let Some(raw) = raw else { return Ok(out) };
    let pairs = pairs(raw).ok_or(LoginError::State)?;
    for (name, value) in pairs {
        let (slot, max, refused) = match name.as_str() {
            "state" => (&mut out.state, MAX_STATE, LoginError::State),
            "code" => (&mut out.code, MAX_STATE, LoginError::Exchange),
            "iss" => (&mut out.iss, MAX_ISS, LoginError::Issuer),
            "error" => (&mut out.error, MAX_ERROR, LoginError::Exchange),
            _ => continue,
        };
        if slot.is_some() || value.len() > max {
            return Err(refused);
        }
        *slot = Some(value);
    }
    Ok(out)
}

/// The code of a provider's `error` parameter: the person said no, the provider could not answer, or anything else.
pub(crate) fn provider_error(error: &str) -> LoginError {
    match error {
        "access_denied" => LoginError::Cancelled,
        "temporarily_unavailable" | "server_error" => LoginError::Unavailable,
        _ => LoginError::Exchange,
    }
}

/// Where a login goes back to: the one `return_to` of the query, by the rule of [`ReturnTo`] (a relative path, never
/// cleaned), and the root for anything else: no query, a long or undecodable one, no `return_to`, or two of them.
pub(crate) fn return_to(raw: Option<&str>) -> ReturnTo {
    let Some(pairs) = raw.and_then(pairs) else {
        return ReturnTo::root();
    };
    let mut wanted = pairs.iter().filter(|(name, _)| name == "return_to");
    match (wanted.next(), wanted.next()) {
        (Some((_, value)), None) => ReturnTo::from_query(value),
        _ => ReturnTo::root(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_plain_callback_query_is_read_and_unknown_names_are_ignored() {
        let q = callback(Some(
            "code=c1&state=s1&iss=https%3A%2F%2Fi.example&session_state=x",
        ))
        .unwrap();
        assert_eq!(q.code.as_deref(), Some("c1"));
        assert_eq!(q.state.as_deref(), Some("s1"));
        assert_eq!(q.iss.as_deref(), Some("https://i.example"));
        assert_eq!(callback(None).unwrap(), Callback::default());
    }

    #[test]
    fn a_repeated_state_code_iss_or_error_is_refused_with_its_own_code() {
        for (raw, code) in [
            ("state=a&state=a", LoginError::State),
            ("code=a&code=b", LoginError::Exchange),
            ("iss=a&iss=a", LoginError::Issuer),
            (
                "error=access_denied&error=access_denied",
                LoginError::Exchange,
            ),
        ] {
            assert_eq!(callback(Some(raw)), Err(code), "{raw}");
        }
    }

    #[test]
    fn a_value_over_its_bound_or_a_query_that_does_not_decode_is_refused() {
        let long = "a".repeat(MAX_STATE + 1);
        assert_eq!(
            callback(Some(&format!("state={long}"))),
            Err(LoginError::State)
        );
        assert_eq!(
            callback(Some(&format!("code={long}"))),
            Err(LoginError::Exchange)
        );
        let iss = "a".repeat(MAX_ISS + 1);
        assert_eq!(
            callback(Some(&format!("iss={iss}"))),
            Err(LoginError::Issuer)
        );
        assert_eq!(callback(Some("state=%ff")), Err(LoginError::State));
        let big = format!("x={}", "a".repeat(MAX_QUERY));
        assert_eq!(callback(Some(&big)), Err(LoginError::State));
        // The bound itself is allowed.
        let edge = "a".repeat(MAX_STATE);
        assert!(callback(Some(&format!("state={edge}"))).is_ok());
    }

    #[test]
    fn the_errors_of_a_provider_are_the_person_saying_no_an_outage_or_a_refusal() {
        assert_eq!(provider_error("access_denied"), LoginError::Cancelled);
        assert_eq!(provider_error("server_error"), LoginError::Unavailable);
        assert_eq!(
            provider_error("temporarily_unavailable"),
            LoginError::Unavailable
        );
        assert_eq!(provider_error("invalid_scope"), LoginError::Exchange);
        assert_eq!(provider_error("whatever"), LoginError::Exchange);
    }

    #[test]
    fn return_to_is_one_relative_path_or_the_root() {
        let to = |raw: &str| return_to(Some(raw)).as_str().to_owned();
        assert_eq!(to("return_to=%2Fdesigns%2F1%3Fa%3Db"), "/designs/1?a=b");
        for bad in [
            "return_to=https%3A%2F%2Fevil.example",
            "return_to=%2F%2Fevil.example",
            "return_to=%2F%5Cevil.example",
            "return_to=designs",
            "return_to=%2Fa&return_to=%2Fb",
            "other=%2Fa",
            "return_to=%ff",
        ] {
            assert_eq!(to(bad), "/", "{bad}");
        }
        assert_eq!(return_to(None).as_str(), "/");
    }

    #[test]
    fn the_debug_of_a_callback_prints_no_value() {
        let q = callback(Some("code=SECRETCODE&state=SECRETSTATE&iss=ISSUER")).unwrap();
        let text = format!("{q:?}");
        for secret in ["SECRETCODE", "SECRETSTATE", "ISSUER"] {
            assert!(!text.contains(secret), "{text}");
        }
        assert!(text.contains("code: true"), "{text}");
    }
}
