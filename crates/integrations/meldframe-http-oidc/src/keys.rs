//! Which key a token names, read before the token is judged, to decide whether the key set held can answer.
//!
//! This is a hint and nothing more. The token is not trusted, and no claim and no key is taken from it: the only use of
//! the `kid` found here is to ask the key cache whether the key set it holds has that name, and so whether to fetch
//! the set again (at most once a minute, whatever tokens arrive: the cache's rule). The rules that judge the header
//! are `meldframe-oidc`'s, and run on the token afterwards, with the key set this hint chose. A token this cannot read
//! is no reason to fetch anything: it is answered from the key set that is held, which refuses it.

use base64::Engine as _;
use base64::engine::general_purpose::URL_SAFE_NO_PAD as B64;
use meldframe_oidc::strict_object;
use serde_json::Value;

/// The longest header this looks at: a header is a few dozen bytes, and the key id is at most 256.
const MAX_HEADER: usize = 1024;
const MAX_KID: usize = 256;

/// The `kid` in the header of `token` (its first dot-separated part), when the header is a small, well-formed JSON
/// object with a non-empty string `kid`.
pub fn kid_hint(token: &str) -> Option<String> {
    let header = token.split('.').next().filter(|h| h.len() <= MAX_HEADER)?;
    let bytes = B64.decode(header).ok()?;
    match strict_object(&bytes)?.remove("kid")? {
        Value::String(kid) if !kid.is_empty() && kid.len() <= MAX_KID => Some(kid),
        _ => None,
    }
}
