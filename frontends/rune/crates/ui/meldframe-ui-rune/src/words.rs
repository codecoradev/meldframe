//! The few words and number formats that every view shares: the word for a name that is nothing, and a count with its noun.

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
