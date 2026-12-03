//! The `jti` of a token: an opaque id held to a form that can be stored and compared.
//!
//! 1 to 255 bytes of visible ASCII (`!` to `~`): no space, control, line break or hidden character, and nothing outside
//! ASCII, so a `jti` can be used as a key and compared byte for byte without a case where two different strings look
//! alike. Visible ASCII still holds a quote and a backslash, so a `jti` is not text to write into a log line as it is.
//! The access token and the logout token read it by this rule, and so does the replay set.

use crate::Claims;
use crate::code::text_of_code;
use serde_json::Value;

/// The most bytes of a `jti`.
pub const MAX_JTI: usize = 255;

/// Whether `jti` is a good one.
pub(crate) fn valid(jti: &str) -> bool {
    !jti.is_empty() && jti.len() <= MAX_JTI && jti.bytes().all(|b| (0x21..=0x7e).contains(&b))
}

/// Why a `jti` is not taken.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum JtiError {
    /// There is no `jti` claim.
    Missing,
    /// It is not a string of 1 to 255 bytes of visible ASCII.
    Invalid,
}

impl JtiError {
    /// A stable code for a log line; the same text as `Display`.
    pub fn code(&self) -> &'static str {
        match self {
            JtiError::Missing => "jti_missing",
            JtiError::Invalid => "jti_invalid",
        }
    }
}

text_of_code!(JtiError);

/// The `jti` of a token that passed [`crate::verify`].
pub(crate) fn read(claims: &Claims) -> Result<String, JtiError> {
    match claims.get("jti") {
        None => Err(JtiError::Missing),
        Some(Value::String(jti)) if valid(jti) => Ok(jti.clone()),
        Some(_) => Err(JtiError::Invalid),
    }
}
