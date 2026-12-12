//! What the page-source checks of this crate share: reading the text of a file of the page or of the shell, and its code.

/// The text of the file at `path`, relative to this crate.
pub fn text_of(path: &str) -> String {
    let path = format!("{}/{path}", env!("CARGO_MANIFEST_DIR"));
    std::fs::read_to_string(&path).unwrap_or_else(|e| panic!("{path}: {e}"))
}

/// The code of the file at `path`: its lines that are not comments, as one text without white space.
pub fn code_of(path: &str) -> String {
    text_of(path)
        .lines()
        .filter(|l| !l.trim_start().starts_with("//"))
        .collect::<String>()
        .split_whitespace()
        .collect()
}
