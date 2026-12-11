//! The few words and number formats that every view shares: the word for a name that is nothing, a count with its noun, a size and a
//! time of the server.

/// What a name that is nothing is called on a screen, once the app layer has made it safe to show (rule U9): all of it was hidden
/// characters, or the core took an empty name (a mode may have one).
pub const NO_NAME: &str = "(no name)";

/// A name for a label, a title or a sentence: the name the app layer gave, or the word for one that is nothing.
pub fn name_of(name: &str) -> &str {
    if name.is_empty() { NO_NAME } else { name }
}

/// The words a table gives for a code, or `general` for a code it has none for (a text that only looks like a code, too).
pub fn words_for(
    table: &'static [(&'static str, &'static str)],
    code: &str,
    general: &'static str,
) -> &'static str {
    table
        .iter()
        .find(|(c, _)| *c == code)
        .map_or(general, |(_, words)| *words)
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

/// A time of the server, which counts milliseconds, as a person reads it: the date and the time to the minute in the zone
/// `utc_offset_min` minutes east of UTC, which the sentence names (`UTC`, `UTC+01:00`).
pub fn when(ms: u64, utc_offset_min: i32) -> String {
    let minutes = i64::try_from(ms / 60_000).unwrap_or(0) + i64::from(utc_offset_min);
    let (days, minute_of_day) = (minutes.div_euclid(1440), minutes.rem_euclid(1440));
    let (y, m, d) = civil(days);
    let zone = match utc_offset_min {
        0 => "UTC".to_owned(),
        n => format!(
            "UTC{}{:02}:{:02}",
            if n < 0 { '-' } else { '+' },
            n.abs() / 60,
            n.abs() % 60
        ),
    };
    format!(
        "{y:04}-{m:02}-{d:02} {:02}:{:02} {zone}",
        minute_of_day / 60,
        minute_of_day % 60
    )
}

/// The calendar date of a day count from 1970-01-01 (Howard Hinnant's `civil_from_days`).
fn civil(days: i64) -> (i64, i64, i64) {
    let z = days + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z.rem_euclid(146_097);
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    (yoe + era * 400 + i64::from(m <= 2), m, d)
}
