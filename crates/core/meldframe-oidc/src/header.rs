//! The header rules: what a token may say about itself, and the one thing it may say about its key.
//!
//! The key comes only from the key set, found by `kid`. A header that carries a key or points to one (`jwk`, `jku`,
//! `x5c`, `x5u`), or that names an extension the verifier would have to understand (`crit`), is refused outright,
//! whatever it holds. `alg` is `RS256` and nothing else: not `none`, not an HMAC, not another RSA hash, not a different
//! spelling. `typ` is compared exactly, against the list the caller expects, and may be required to be there.

use crate::VerifyError;
use crate::json;
use crate::jwks::MAX_KID;
use serde_json::Value;

const FORBIDDEN: [&str; 5] = ["jku", "jwk", "x5u", "x5c", "crit"];

/// The `kid` of a header that passes every rule. `typ_required` makes a header with no `typ` a refusal too.
pub(crate) fn read(bytes: &[u8], typ: &[&str], typ_required: bool) -> Result<String, VerifyError> {
    let header = json::object(bytes).ok_or(VerifyError::Malformed)?;
    if header.get("alg").and_then(Value::as_str) != Some("RS256") {
        return Err(VerifyError::BadAlg);
    }
    if FORBIDDEN.iter().any(|name| header.contains_key(*name)) {
        return Err(VerifyError::ForbiddenHeader);
    }
    match header.get("typ") {
        None if typ_required => return Err(VerifyError::BadTyp),
        Some(t) if !t.as_str().is_some_and(|t| typ.contains(&t)) => {
            return Err(VerifyError::BadTyp);
        }
        _ => {}
    }
    match header.get("kid").and_then(Value::as_str) {
        Some(kid) if !kid.is_empty() && kid.len() <= MAX_KID => Ok(kid.to_owned()),
        _ => Err(VerifyError::BadKid),
    }
}
