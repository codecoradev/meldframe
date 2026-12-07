//! The code of an error answer, which every answer of the app layer reads: it is in the crate with or without the
//! `access` feature.

// Under WASM these tests run through wasm-bindgen-test (`just wasm-test`), from the same source as the native run.
#[cfg(target_arch = "wasm32")]
use wasm_bindgen_test::wasm_bindgen_test as test;

use meldframe_app_access::{error_code, is_code};

#[test]
fn the_code_of_an_error_is_a_short_word_or_unavailable() {
    assert_eq!(error_code(r#"{"error":{"code":"not_found"}}"#), "not_found");
    assert_eq!(
        error_code(r#"{"error":{"code":"quota_ops_per_minute"}}"#),
        "quota_ops_per_minute"
    );
    for body in [
        "",
        "null",
        "[]",
        r#"{"error":"x"}"#,
        r#"{"error":{"code":5}}"#,
        r#"{"error":{"code":"Not Found"}}"#,
        r#"{"error":{"code":"E_TOO_LONG"}}"#,
        r#"{"error":{"code":"_x"}}"#,
        "<html>",
    ] {
        assert_eq!(error_code(body), "unavailable", "{body}");
    }
    assert!(is_code(&"a".repeat(64)) && !is_code(&"a".repeat(65)));
    assert!(is_code("a1_b") && !is_code("1a") && !is_code("") && !is_code("a-b"));
}
