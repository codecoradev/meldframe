//! An address the client may call: a plain address, made once and never rebuilt from text.
//!
//! Every fetch takes a [`Target`], so an address that was not checked cannot be fetched: the issuer is made one when the
//! settings are made, and each endpoint of the discovery document when the document is read. The shape is the one of
//! `meldframe-oidc` ([`meldframe_oidc::plain_address`]: https with a lower-case DNS name of two labels or more, or http
//! for `localhost`, `127.0.0.1` and `[::1]` only; no name and password, no query, no fragment, no escape, plain ASCII).
//! So `https` is for a name and never for an IP address, and plain `http` is for this machine alone: there is no way to
//! make the client call out in the clear to another host, whatever the configuration or a discovery document says. The
//! certificate of an `https` address is checked by the client (`fetch.rs`), for that name, on every connection.

use meldframe_oidc::plain_address;

/// Why an address is no [`Target`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum TargetError {
    /// Not a plain address.
    Shape,
}

/// A checked address and its origin.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Target {
    url: String,
    origin: String,
}

impl Target {
    pub(crate) fn parse(url: &str) -> Result<Target, TargetError> {
        let secure = url.starts_with("https://");
        if !plain_address(url) {
            return Err(TargetError::Shape);
        }
        let (scheme, rest) = if secure {
            ("https", &url["https://".len()..])
        } else {
            ("http", &url["http://".len()..])
        };
        let authority = &rest[..rest.find('/').unwrap_or(rest.len())];
        // A host with no port is the default port of its scheme, so `https://h` and `https://h:443` are one origin.
        let has_port = match authority.strip_prefix("[::1]") {
            Some(after) => !after.is_empty(),
            None => authority.contains(':'),
        };
        let default = if secure { 443 } else { 80 };
        let origin = if has_port {
            format!("{scheme}://{authority}")
        } else {
            format!("{scheme}://{authority}:{default}")
        };
        Ok(Target {
            url: url.to_owned(),
            origin,
        })
    }

    pub(crate) fn as_str(&self) -> &str {
        &self.url
    }

    /// `scheme://host:port`, the port always written.
    pub(crate) fn origin(&self) -> &str {
        &self.origin
    }
}
