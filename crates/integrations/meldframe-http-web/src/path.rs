//! The request path as a list of safe file names, or the reason it is refused.

/// The longest path read, in bytes, before any decoding.
pub const MAX_PATH: usize = 1024;

/// The most segments a path may have: the build has a directory of assets and no deeper tree.
pub const MAX_SEGMENTS: usize = 16;

/// Why a path is not looked up at all.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Refusal {
    /// Over [`MAX_PATH`] bytes or [`MAX_SEGMENTS`] segments: 414.
    TooLong,
    /// Not a path this server could mean: a bad escape, text that is not UTF-8, a control character, a backslash, a colon, an
    /// encoded slash, a `.` or `..` segment or an empty segment: 400.
    Malformed,
    /// A name that is never served (a file that starts with a dot): 404, the same as a file that is not there.
    Hidden,
}

/// What a path names: the root (`/`, served as `index.html`), or a file by its segments. A path that ends in a slash
/// names a directory and is [`Target::Directory`] (never served: the build is a flat set of files, with no listing).
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Target {
    Root,
    File(Vec<String>),
    Directory,
}

/// Reads the path of a request target (no query, no fragment). Each segment is decoded on its own, so `%2f` can never
/// become a separator and `%2e%2e` is the `..` that it is; a decoded segment is judged, never the raw one.
pub fn parse(raw: &str) -> Result<Target, Refusal> {
    if raw.len() > MAX_PATH {
        return Err(Refusal::TooLong);
    }
    let Some(rest) = raw.strip_prefix('/') else {
        return Err(Refusal::Malformed);
    };
    if rest.is_empty() {
        return Ok(Target::Root);
    }
    let (rest, directory) = match rest.strip_suffix('/') {
        Some(inner) => (inner, true),
        None => (rest, false),
    };
    let mut segments = Vec::new();
    for part in rest.split('/') {
        if segments.len() == MAX_SEGMENTS {
            return Err(Refusal::TooLong);
        }
        segments.push(segment(part)?);
    }
    if directory {
        return Ok(Target::Directory);
    }
    Ok(Target::File(segments))
}

fn segment(part: &str) -> Result<String, Refusal> {
    let decoded = decode(part)?;
    if decoded.is_empty() || decoded == "." || decoded == ".." {
        return Err(Refusal::Malformed);
    }
    if decoded
        .chars()
        .any(|c| meldframe_text::is_hidden_text(c) || matches!(c, '/' | '\\' | ':'))
    {
        return Err(Refusal::Malformed);
    }
    if decoded.starts_with('.') {
        return Err(Refusal::Hidden);
    }
    Ok(decoded)
}

/// Percent-decoding that refuses what it cannot read: a `%` that is not followed by two hex digits, and bytes that are
/// not UTF-8. Nothing is guessed and nothing is passed through.
fn decode(part: &str) -> Result<String, Refusal> {
    let bytes = part.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'%' {
            let pair = bytes.get(i + 1..i + 3).ok_or(Refusal::Malformed)?;
            let hi = hex(pair[0]).ok_or(Refusal::Malformed)?;
            let lo = hex(pair[1]).ok_or(Refusal::Malformed)?;
            out.push(hi << 4 | lo);
            i += 3;
        } else {
            out.push(bytes[i]);
            i += 1;
        }
    }
    String::from_utf8(out).map_err(|_| Refusal::Malformed)
}

fn hex(b: u8) -> Option<u8> {
    char::from(b)
        .to_digit(16)
        .and_then(|d| u8::try_from(d).ok())
}

#[cfg(test)]
#[path = "path_tests.rs"]
mod tests;
