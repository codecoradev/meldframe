//! Names made by hashing: the name of a session or a login attempt is the SHA-256 of its cookie value, and the key of a
//! client is the SHA-256 of its id, so no table of this crate holds a cookie or is searched by a secret.

use sha2::{Digest, Sha256};

/// The digits of a SHA-256, written in lower-case hexadecimal.
pub const DIGEST_LEN: usize = 64;

/// The SHA-256 of `text` as [`DIGEST_LEN`] lower-case hexadecimal digits.
pub fn sha256_hex(text: &str) -> String {
    const DIGITS: &[u8; 16] = b"0123456789abcdef";
    let mut out = String::with_capacity(DIGEST_LEN);
    for byte in Sha256::digest(text.as_bytes()) {
        out.push(char::from(DIGITS[usize::from(byte >> 4)]));
        out.push(char::from(DIGITS[usize::from(byte & 15)]));
    }
    out
}

/// Whether `s` has the shape [`sha256_hex`] writes. It says nothing about what was hashed.
pub fn is_digest(s: &str) -> bool {
    s.len() == DIGEST_LEN
        && s.bytes()
            .all(|b| b.is_ascii_hexdigit() && !b.is_ascii_uppercase())
}

macro_rules! digest_type {
    ($(#[$doc:meta])* $name:ident, $shown:literal) => {
        $(#[$doc])*
        #[derive(Clone, PartialEq, Eq, Hash, PartialOrd, Ord)]
        pub struct $name(String);

        impl $name {
            /// The name of `text`: its SHA-256 as 64 lower-case hexadecimal digits.
            pub fn of(text: &str) -> Self {
                Self($crate::digest::sha256_hex(text))
            }

            /// A name read back from a store, refused unless it has exactly the shape [`Self::of`] writes.
            pub fn parse(s: &str) -> Result<Self, $crate::BadId> {
                if $crate::digest::is_digest(s) {
                    Ok(Self(s.to_owned()))
                } else {
                    Err($crate::BadId)
                }
            }

            /// The name as text.
            pub fn as_str(&self) -> &str {
                &self.0
            }
        }

        impl ::std::fmt::Debug for $name {
            fn fmt(&self, f: &mut ::std::fmt::Formatter<'_>) -> ::std::fmt::Result {
                if $shown {
                    write!(f, "{}({})", stringify!($name), self.0)
                } else {
                    write!(f, "{}(<redacted>)", stringify!($name))
                }
            }
        }
    };
}

/// The bytes of entropy one cookie value takes: 256 bits.
pub const SECRET_ENTROPY: usize = 32;

/// The bytes the caller drew were not random enough to make a secret: one byte repeated is a stuck generator.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct WeakEntropy;

impl std::fmt::Display for WeakEntropy {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "the entropy is one byte repeated")
    }
}

impl std::error::Error for WeakEntropy {}

macro_rules! secret_type {
    ($(#[$doc:meta])* $name:ident, $hashed:ident) => {
        $(#[$doc])*
        #[derive(Clone, PartialEq, Eq)]
        pub struct $name(String);

        impl $name {
            /// The cookie value of 256 bits of entropy: 43 characters of base64url. A value of one byte repeated is
            /// refused.
            pub fn from_entropy(
                bytes: &[u8; $crate::digest::SECRET_ENTROPY],
            ) -> Result<Self, $crate::digest::WeakEntropy> {
                use ::base64::Engine as _;
                if bytes.iter().all(|b| *b == bytes[0]) {
                    return Err($crate::digest::WeakEntropy);
                }
                Ok(Self(::base64::engine::general_purpose::URL_SAFE_NO_PAD.encode(bytes)))
            }

            /// The text for the `Set-Cookie` header.
            pub fn cookie(&self) -> &str {
                &self.0
            }

            /// The name the store holds for this cookie.
            pub fn name(&self) -> $hashed {
                $hashed::of(&self.0)
            }
        }

        impl ::std::fmt::Debug for $name {
            fn fmt(&self, f: &mut ::std::fmt::Formatter<'_>) -> ::std::fmt::Result {
                write!(f, "{}(<redacted>)", stringify!($name))
            }
        }
    };
}

pub(crate) use digest_type;
pub(crate) use secret_type;
