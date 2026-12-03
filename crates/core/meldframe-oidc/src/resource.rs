//! The identifier of the protected resource: the one address an access token must be made for (ADR-0022, RFC 8707).
//!
//! It is held to the shape of every other address of this crate (`https`, or `http` for loopback; a lower-case DNS
//! host of two labels or more; no query, fragment, escape, name and password or dot segment; at most 2,048 bytes) and
//! is written without a trailing slash, because the audience of a token is compared to it as a string and a slash is
//! another resource. A value that passes cannot carry a quote, a backslash or a line break, which is what lets the
//! metadata document and the challenge write it into a header and a JSON text with no more care.

use crate::authorize::plain_address;
use crate::code::text_of_code;

/// The well-known path of the metadata document at the root of the origin (RFC 9728).
pub const METADATA_ROOT_PATH: &str = "/.well-known/oauth-protected-resource";

/// A resource identifier: `<public origin>/mcp`, canonical.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Resource(String);

impl Resource {
    /// The resource at `address`, or the rule it breaks.
    pub fn new(address: &str) -> Result<Resource, ResourceError> {
        if !plain_address(address) {
            return Err(ResourceError::BadAddress);
        }
        if address.ends_with('/') {
            return Err(ResourceError::TrailingSlash);
        }
        Ok(Resource(address.to_owned()))
    }

    /// The address, as it must appear in `aud`.
    pub fn as_str(&self) -> &str {
        &self.0
    }

    /// Where the metadata document of this resource is served (RFC 9728 section 3.1): the well-known path put between
    /// the host and the path of the resource, `<origin>/.well-known/oauth-protected-resource/mcp` for `<origin>/mcp`.
    pub fn metadata_url(&self) -> String {
        let origin = self.origin_len();
        format!("{}{}", &self.0[..origin], self.metadata_path())
    }

    /// The path of [`Resource::metadata_url`], for a router: `/.well-known/oauth-protected-resource/mcp`. The root
    /// form, [`METADATA_ROOT_PATH`], is served beside it.
    pub fn metadata_path(&self) -> String {
        format!("{METADATA_ROOT_PATH}{}", &self.0[self.origin_len()..])
    }

    /// The length of `scheme://authority`: the address up to the first `/` after the host.
    fn origin_len(&self) -> usize {
        let scheme = self.0.find("://").map_or(0, |i| i + 3);
        self.0[scheme..]
            .find('/')
            .map_or(self.0.len(), |i| scheme + i)
    }
}

/// Why an address is no resource. The words repeat nothing of the address.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ResourceError {
    /// Not a plain `https` (or loopback `http`) address.
    BadAddress,
    /// The address ends with a slash.
    TrailingSlash,
}

impl ResourceError {
    /// A stable code for a log line; the same text as `Display`.
    pub fn code(&self) -> &'static str {
        match self {
            ResourceError::BadAddress => "resource_invalid",
            ResourceError::TrailingSlash => "resource_trailing_slash",
        }
    }
}

text_of_code!(ResourceError);
