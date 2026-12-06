//! A good credential that is not let in (ADR-0022, slice 15c): the four words of a refusal about the grant, and that
//! none of them is read as a wrong credential or as an outage.

// Under WASM these tests run through wasm-bindgen-test (`just wasm-test`), from the same source as the native run.
#[cfg(target_arch = "wasm32")]
use wasm_bindgen_test::wasm_bindgen_test as test;

use meldframe_auth::{AuthError, Denial};

const ALL: [Denial; 4] = [
    Denial::GrantPending,
    Denial::GrantRevoked,
    Denial::GrantRequiresSignIn,
    Denial::GrantLimit,
];

#[test]
fn each_denial_has_the_code_the_error_table_lists() {
    let codes: Vec<&str> = ALL.iter().map(|d| d.code()).collect();
    assert_eq!(
        codes,
        [
            "grant_pending",
            "grant_revoked",
            "grant_requires_sign_in",
            "grant_limit"
        ]
    );
}

#[test]
fn a_denial_is_neither_a_wrong_credential_nor_an_outage() {
    for d in ALL {
        let e = AuthError::Denied(d);
        assert_ne!(e, AuthError::Unauthenticated);
        assert!(!matches!(e, AuthError::Unavailable(_)));
        assert!(e.to_string().ends_with(d.code()), "{e}");
    }
}
