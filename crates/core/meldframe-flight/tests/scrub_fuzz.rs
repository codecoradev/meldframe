//! A small fixed-seed fuzz of the scrubber: it never panics, and scrubbing what was scrubbed changes nothing. The
//! seed and the number of cases are fixed so a failure repeats.

use meldframe_flight::Scrubber;

const PARTS: &[&str] = &[
    "token",
    "=",
    ":",
    " ",
    "\t",
    "\n",
    "\"",
    "'",
    "\\",
    "\\\"",
    "Bearer ",
    "Authorization:",
    "Cookie:",
    "https://",
    "u:p@",
    "/",
    "?",
    "#",
    "&",
    "eyJ",
    "ghp_",
    "mf_",
    "abcdEFGH1234",
    "0123456789abcdef",
    "Some(",
    ")",
    "[redacted]",
    "ｔｏｋｅｎ",
    "＝",
    "é",
    "日本",
    "\u{301}",
    "　",
    "\u{a0}",
    "@",
    ".",
    "==",
    "[",
    "]",
    "{",
    "}",
    ",",
    "<",
    ">",
    "--",
    "password",
    "<password>",
    "hunter2pw",
    "😀",
    "=>",
    "(",
    "-",
    "_",
    "x-",
    "api-key",
    "\r\n",
];

fn next(seed: &mut u64) -> u64 {
    *seed ^= *seed << 13;
    *seed ^= *seed >> 7;
    *seed ^= *seed << 17;
    *seed
}

#[test]
fn no_case_panics_and_scrubbing_twice_is_scrubbing_once() {
    let plain = Scrubber::new();
    let mut with_literals = Scrubber::new();
    assert!(with_literals.add_literal("hunter2pw") && with_literals.add_literal("abcdEFGH"));
    let mut seed = 0x1234_5678_u64;
    for case in 0..4_000 {
        let parts = (next(&mut seed) % 16) as usize;
        let text: String = (0..parts)
            .map(|_| PARTS[(next(&mut seed) % PARTS.len() as u64) as usize])
            .collect();
        for (name, scrubber) in [("plain", &plain), ("literals", &with_literals)] {
            let once = scrubber.scrub(&text);
            assert_eq!(
                scrubber.scrub(&once),
                once,
                "case {case} ({name}): {text:?}"
            );
            let known = scrubber.scrub_known_form(&text);
            assert_eq!(
                scrubber.scrub_known_form(&known),
                known,
                "case {case} ({name}, known form): {text:?}"
            );
        }
    }
}
