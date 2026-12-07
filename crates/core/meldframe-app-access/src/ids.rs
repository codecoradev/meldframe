//! The shape of the ids the access routes use, checked before any lookup (ADR-0022: "grant and approval ids must match
//! their format"). A person, a workspace and a grant are a prefix and 20 lowercase base32 characters; an approval is
//! `apr_` and 32 lowercase hex digits.

use meldframe_protocol::is_lower_hex;

const BASE32: &[u8; 32] = b"abcdefghijklmnopqrstuvwxyz234567";

fn base32(prefix: &str, s: &str) -> bool {
    s.strip_prefix(prefix)
        .is_some_and(|body| body.len() == 20 && body.bytes().all(|b| BASE32.contains(&b)))
}

/// `per_` and 20 base32 characters.
pub fn is_person_id(s: &str) -> bool {
    base32("per_", s)
}

/// `ws_` and 20 base32 characters.
pub fn is_workspace_id(s: &str) -> bool {
    base32("ws_", s)
}

/// `gr_` and 20 base32 characters.
pub fn is_grant_id(s: &str) -> bool {
    base32("gr_", s)
}

/// `apr_` and 32 lowercase hex digits.
pub fn is_approval_id(s: &str) -> bool {
    s.strip_prefix("apr_")
        .is_some_and(|body| body.len() == 32 && is_lower_hex(body))
}
