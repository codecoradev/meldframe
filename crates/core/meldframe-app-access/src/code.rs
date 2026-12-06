//! The code of an error answer of the server, read once for every route of the app layer.

use crate::json;

/// The code of an error answer: a short snake_case word, else `unavailable`. The body may come from a proxy, so it is
/// read as JSON and nothing else of it is kept.
pub fn error_code(body: &str) -> String {
    let code = json::parse(body).and_then(|v| {
        let error = json::field(v.as_object()?, "error")?.as_object()?;
        json::text(error, "code").map(String::from)
    });
    match code {
        Some(c) if is_code(&c) => c,
        _ => "unavailable".into(),
    }
}

/// A code the app layer keeps: at most 64 bytes, lower case letters, digits and `_`, starting with a letter.
pub fn is_code(c: &str) -> bool {
    c.len() <= 64
        && c.starts_with(|f: char| f.is_ascii_lowercase())
        && c.bytes()
            .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'_')
}
