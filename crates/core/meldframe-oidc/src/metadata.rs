//! The protected resource metadata document of RFC 9728 (ADR-0022): what an MCP client reads, from the address in the
//! challenge, to learn which authorization server to ask.
//!
//! The document is built by hand as canonical JSON, so it is the same text every time and a golden file can hold it:
//! compact, the four members in sorted order (`authorization_servers`, `bearer_methods_supported`, `resource`,
//! `scopes_supported`), every string written by `serde_json`'s escaping. `resource` is the canonical [`Resource`];
//! `authorization_servers` is the one issuer, held to the plain address shape of the login flow (its helper is shared);
//! `bearer_methods_supported` is `["header"]` (a token in a query string lands in logs); `scopes_supported` is
//! `offline_access` (without it a client gets a one-hour token and no refresh) and, only with the tier words required, the
//! three tier words in the order Read, Change, Delete.

use crate::access::TierMode;
use crate::authorize::plain_address;
use crate::code::text_of_code;
use crate::resource::Resource;
use crate::scope::TierSet;

/// The scope word that asks the provider for a refresh token.
pub(crate) const OFFLINE_ACCESS: &str = "offline_access";

/// The document for `resource`, naming `authorization_server` (the issuer) as the one that issues its tokens.
pub fn metadata_document(
    resource: &Resource,
    authorization_server: &str,
    mode: TierMode,
) -> Result<String, MetadataError> {
    if !plain_address(authorization_server) {
        return Err(MetadataError::BadAuthorizationServer);
    }
    let mut scopes = vec![OFFLINE_ACCESS];
    if mode == TierMode::Required {
        scopes.extend(TierSet::all().words());
    }
    let list = |items: &[&str]| {
        items
            .iter()
            .map(|i| string(i))
            .collect::<Vec<_>>()
            .join(",")
    };
    Ok(format!(
        "{{\"authorization_servers\":[{}],\"bearer_methods_supported\":[{}],\"resource\":{},\"scopes_supported\":[{}]}}",
        list(&[authorization_server]),
        list(&["header"]),
        string(resource.as_str()),
        list(&scopes),
    ))
}

/// One JSON string, escaped.
fn string(text: &str) -> String {
    serde_json::to_string(text).expect("a string is JSON")
}

/// Why no document is made. The words repeat nothing of the address.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MetadataError {
    /// The authorization server is not a plain `https` (or loopback `http`) address.
    BadAuthorizationServer,
}

impl MetadataError {
    /// A stable code for a log line; the same text as `Display`.
    pub fn code(&self) -> &'static str {
        match self {
            MetadataError::BadAuthorizationServer => "authorization_server_invalid",
        }
    }
}

text_of_code!(MetadataError);
