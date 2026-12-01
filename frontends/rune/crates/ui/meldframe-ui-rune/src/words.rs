//! The few words and number formats that every view shares: the word for a name that is nothing, a count with its noun, and a size.

/// What a name that is nothing is called on a screen, once the app layer has made it safe to show (rule U9): all of it was hidden
/// characters, or the core took an empty name (a mode may have one).
pub const NO_NAME: &str = "(no name)";

/// A name for a label, a title or a sentence: the name the app layer gave, or the word for one that is nothing.
pub fn name_of(name: &str) -> &str {
    if name.is_empty() { NO_NAME } else { name }
}

/// A count with its noun, `1 use` and `2 uses`, with a comma between thousands as the web client writes it (`5,000 variables`).
pub fn plural(n: usize, one: &str, many: &str) -> String {
    let digits = n.to_string();
    let mut grouped = String::new();
    for (i, c) in digits.chars().enumerate() {
        if i > 0 && (digits.len() - i).is_multiple_of(3) {
            grouped.push(',');
        }
        grouped.push(c);
    }
    format!("{grouped} {}", if n == 1 { one } else { many })
}

/// A size in words, to a tenth of a KiB or MiB (a size that rounds to 1,024.0 KiB reads 1.0 MiB). `None`, which the app layer says when
/// there is no file, is said and never drawn as 0 bytes.
pub fn size_text(bytes: Option<usize>) -> String {
    size_text_u64(bytes.map(|b| b as u64))
}

/// [`size_text`] for a size of any `u64`. The rounding multiplies by ten, which a `usize` cannot do above about 429 MB on wasm32, so the
/// sum is made in `u128`; a size the dialog refuses as too large can be of any size.
pub fn size_text_u64(bytes: Option<u64>) -> String {
    let Some(b) = bytes else {
        return "Unknown size".to_owned();
    };
    let tenths = |unit: u128| (u128::from(b) * 10 + unit / 2) / unit;
    let (kib, mib) = (tenths(1024), tenths(1024 * 1024));
    if b >= 1024 * 1024 || kib >= 10_240 {
        format!("{}.{} MiB", mib / 10, mib % 10)
    } else if b >= 1024 {
        format!("{}.{} KiB", kib / 10, kib % 10)
    } else if b == 1 {
        "1 byte".to_owned()
    } else {
        format!("{b} bytes")
    }
}
