//! The rules for what a download is called and what type it says it has: the app layer hands over a name it made safe, and this
//! is the second look, in the one place a file is made.

use meldframe_text::{MAX_FILE_NAME, is_control_char, is_hidden_text};

/// The most bytes of a download's name: what the usual file systems take.
pub const MAX_NAME_BYTES: usize = 255;

/// Why a name or a type was refused.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum NameRefused {
    Empty,
    TooLong,
    /// A control character, or one that hides (a right-to-left override, a zero-width space): the name would read as another.
    Hidden,
    /// A path separator or a character a file system reserves: `/ \ : * ? " < > |`.
    Reserved,
    /// A leading dot (a hidden file), a trailing dot or space, or `.` and `..`.
    Edge,
    /// A media type that is not the plain form `type/subtype`.
    BadType,
}

/// The name a download may have, as it is, or why not. Nothing is rewritten: a name that needs it is not the app layer's. At most
/// 128 characters and 255 bytes. The names a system keeps for devices (`CON`, `NUL`, `COM1`) are not known here: the browser
/// renames them on the way to the disk.
pub fn download_name(raw: &str) -> Result<&str, NameRefused> {
    if raw.is_empty() {
        return Err(NameRefused::Empty);
    }
    if raw.chars().count() > MAX_FILE_NAME || raw.len() > MAX_NAME_BYTES {
        return Err(NameRefused::TooLong);
    }
    if raw.chars().any(|c| is_control_char(c) || is_hidden_text(c)) {
        return Err(NameRefused::Hidden);
    }
    if raw.chars().any(|c| "/\\:*?\"<>|".contains(c)) {
        return Err(NameRefused::Reserved);
    }
    if raw.starts_with('.') || raw.ends_with('.') || raw.ends_with(' ') {
        return Err(NameRefused::Edge);
    }
    Ok(raw)
}

/// A media type of the plain form `type/subtype` (lower case letters, digits and `. + -`, at most 100 characters), or why not.
/// `text/html` and `image/svg+xml` pass: a Blob of either is only ever saved through a link with `download`, which never
/// navigates to it, so it is not run in the page's origin.
pub fn media_type(raw: &str) -> Result<&str, NameRefused> {
    let part = |s: &str| {
        !s.is_empty()
            && s.bytes()
                .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b".+-".contains(&b))
    };
    match raw.split_once('/') {
        Some((a, b)) if raw.len() <= 100 && part(a) && part(b) => Ok(raw),
        _ => Err(NameRefused::BadType),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_plain_name_passes_as_it_is() {
        assert_eq!(download_name("Frame 1@2x.png"), Ok("Frame 1@2x.png"));
        assert_eq!(download_name("variables.css"), Ok("variables.css"));
    }

    #[test]
    fn a_name_that_could_leave_the_folder_or_read_as_another_is_refused() {
        assert_eq!(download_name(""), Err(NameRefused::Empty));
        assert_eq!(
            download_name("../../etc/passwd"),
            Err(NameRefused::Reserved)
        );
        assert_eq!(download_name("a\\b.png"), Err(NameRefused::Reserved));
        assert_eq!(download_name("c:evil.exe"), Err(NameRefused::Reserved));
        assert_eq!(download_name("a\u{202e}gnp.exe"), Err(NameRefused::Hidden));
        assert_eq!(download_name("a\u{200b}b.png"), Err(NameRefused::Hidden));
        assert_eq!(download_name("a\nb.png"), Err(NameRefused::Hidden));
        assert_eq!(download_name("a\0b.png"), Err(NameRefused::Hidden));
        assert_eq!(download_name(".htaccess"), Err(NameRefused::Edge));
        assert_eq!(download_name(".."), Err(NameRefused::Edge));
        assert_eq!(download_name("name."), Err(NameRefused::Edge));
        assert_eq!(download_name("name "), Err(NameRefused::Edge));
        assert_eq!(
            download_name(&"a".repeat(MAX_FILE_NAME + 1)),
            Err(NameRefused::TooLong)
        );
        assert!(download_name(&"a".repeat(MAX_FILE_NAME)).is_ok());
    }

    #[test]
    fn a_name_is_capped_in_bytes_as_well_as_in_characters() {
        // 128 characters of three bytes each are 384 bytes: more than a file system takes (255 on the usual ones).
        let wide = "\u{20ac}";
        assert_eq!(download_name(&wide.repeat(100)), Err(NameRefused::TooLong));
        assert_eq!(
            download_name(&wide.repeat(85)),
            Ok(wide.repeat(85).as_str())
        );
        assert_eq!(download_name(&wide.repeat(86)), Err(NameRefused::TooLong));
        // The byte after the limit: 255 bytes pass and 256 do not, with fewer than 128 characters either way.
        assert_eq!(
            download_name(&format!("{}a", wide.repeat(85))),
            Err(NameRefused::TooLong)
        );
        assert_eq!(
            download_name(&(wide.repeat(84) + "aaa")),
            Ok((wide.repeat(84) + "aaa").as_str())
        );
        assert_eq!(
            download_name(&"a".repeat(MAX_NAME_BYTES)),
            Err(NameRefused::TooLong),
            "128 characters is the other cap"
        );
    }

    #[test]
    fn what_a_system_makes_of_a_reserved_name_is_the_systems_to_say() {
        // `CON.txt`, `nul` and `COM1.png` are names Windows treats as devices: the rules here do not know the systems a file lands
        // on, and the browser renames them when it saves. They pass by design.
        for name in ["CON.txt", "nul", "COM1.png", "aux.csv"] {
            assert_eq!(download_name(name), Ok(name));
        }
    }

    #[test]
    fn a_media_type_is_the_plain_form_or_nothing() {
        assert_eq!(media_type("image/png"), Ok("image/png"));
        assert_eq!(media_type("text/css"), Ok("text/css"));
        assert_eq!(
            media_type("application/vnd.api+json"),
            Ok("application/vnd.api+json")
        );
        for bad in [
            "",
            "png",
            "image/",
            "/png",
            "image/png; charset=x",
            "Image/PNG",
            "image/png\r\nx: y",
            "text/html,evil/x",
        ] {
            assert!(media_type(bad).is_err(), "{bad:?}");
        }
        assert!(media_type(&format!("a/{}", "b".repeat(100))).is_err());
    }
}
