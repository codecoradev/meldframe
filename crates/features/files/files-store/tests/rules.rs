//! The rules every adapter and transport share: the title, the page size and the cursor.

// Under WASM these tests run through wasm-bindgen-test, from the same source as the native run.
#[cfg(target_arch = "wasm32")]
use wasm_bindgen_test::wasm_bindgen_test as test;

use files_store::{
    Cursor, DEFAULT_PAGE, MAX_PAGE, MAX_TITLE_BYTES, MAX_TITLE_CHARS, Title, page_limit,
};

#[test]
fn a_plain_title_is_kept_as_written() {
    let title = Title::parse("  Landing page v2  ").unwrap();
    assert_eq!(title.as_str(), "  Landing page v2  ");
}

#[test]
fn a_blank_title_is_refused() {
    for text in ["", " ", "\t", "   \u{a0}  "] {
        assert!(Title::parse(text).is_err(), "{text:?}");
    }
}

#[test]
fn a_title_with_a_line_break_or_a_hidden_character_is_refused_not_cleaned() {
    for text in [
        "a\nb",
        "a\rb",
        "a\u{202e}b",
        "a\u{200b}b",
        "a\0b",
        "a\u{1b}b",
    ] {
        assert!(Title::parse(text).is_err(), "{text:?}");
    }
}

#[test]
fn a_title_is_held_to_its_characters_and_its_bytes() {
    assert!(Title::parse(&"a".repeat(MAX_TITLE_CHARS)).is_ok());
    assert!(Title::parse(&"a".repeat(MAX_TITLE_CHARS + 1)).is_err());
    // 128 four-byte characters are 512 bytes: the character count and the byte count both hold at the edge.
    assert!(Title::parse(&"\u{1f300}".repeat(MAX_TITLE_CHARS)).is_ok());
    assert_eq!(MAX_TITLE_CHARS * 4, MAX_TITLE_BYTES);
    assert!(Title::parse(&"\u{1f300}".repeat(MAX_TITLE_CHARS + 1)).is_err());
}

#[test]
fn a_page_is_one_to_a_hundred_items_and_fifty_by_default() {
    assert_eq!(page_limit(None), DEFAULT_PAGE);
    assert_eq!(page_limit(Some(0)), 1);
    assert_eq!(page_limit(Some(1)), 1);
    assert_eq!(page_limit(Some(100)), 100);
    assert_eq!(page_limit(Some(101)), MAX_PAGE);
    assert_eq!(page_limit(Some(usize::MAX)), MAX_PAGE);
}

#[test]
fn a_cursor_reads_back_what_it_wrote() {
    let cursor = Cursor {
        created_ms: 1_765_000_000_000,
        id: "f_abc234".into(),
    };
    assert_eq!(Cursor::parse(&cursor.encode()).unwrap(), cursor);
    let zero = Cursor {
        created_ms: 0,
        id: "a".into(),
    };
    assert_eq!(Cursor::parse(&zero.encode()).unwrap(), zero);
}

#[test]
fn a_cursor_the_server_did_not_write_is_refused() {
    let bad = [
        "",
        ":",
        "5",
        "5:",
        ":a",
        "x:a",
        "05:a",
        "-1:a",
        "+1:a",
        "1 :a",
        "1234567890123456:a",
        "1:a/b",
        "1:a\\b",
        "1:..",
        "1:a\nb",
        "99999999999999999999:a",
    ];
    for text in bad {
        assert!(Cursor::parse(text).is_err(), "{text:?}");
    }
}
